// SPDX-License-Identifier: MIT
//! Copy of components with their history for another design (mitcad#8101;
//! `reference/solid-features.md`, "copy_components" and
//! "paste_components").
//!
//! [`Document::copy_components`] takes the chosen occurrences as they are
//! now, unsaved edits included, as a design of their own
//! ([`CopiedComponents`]): the chosen components, each placed in the root
//! where it is in the design copied from, with everything placed in them,
//! their features, parameters and what is kept beside the timeline. A
//! component placed more than once stays one component. The rest of the
//! design is left out, and with it what the copy cannot have:
//!
//! - A joint, a sketch or another feature without bodies that refers to
//!   something outside the chosen components is left out. What a joint
//!   placed stays where it is, as after Delete.
//! - A component with a body that needs something outside (a feature on
//!   another component's geometry, a cut of the assembly around it) comes as
//!   its bodies, as Paste New of a component made
//!   from bodies does: its features could not give the same shape there.
//!
//! An Extrude or another feature of the root that made a chosen component
//! (New Component) comes along with the sketches it uses, as in Paste New;
//! where it uses bodies too, the component comes as its bodies.
//!
//! [`CopiedComponents::notes`] says in words what the copy does not have. The result holds the
//! design's text, so that it can be kept on a clipboard and pasted after the
//! design copied from has changed or closed.
//!
//! [`Document::paste_components`] copies them into the active component as
//! Insert Component copies a design (`copy.rs`): in a component made for
//! the copy only, out of which the pasted ones are then taken, so that all
//! of them share one mapping of components, parameters and references. One
//! undo step; a refusal or a cancel leaves the design as it was.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::copy::{CopiedItems, CopySource};
use super::timeline_entries::TimelineEntryKind;
use super::{DocState, Document, MassTarget, ModelError, invalid};
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::recompute::ChangeHead;
use crate::transform::Transform;

/// What Copy took of a design's components ([`Document::copy_components`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopiedComponents {
    /// The chosen components as a design of their own, in the form of a
    /// design file.
    pub design: String,
    /// The folder of the design copied from, to which files that the copy
    /// names (images, linked drawings) are relative; None for one that was
    /// never saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// The chosen occurrences' names, in the order they were chosen.
    #[serde(default)]
    pub names: Vec<String>,
    /// What the copy does not have as the design has it, a line each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// What [`Document::paste_components`] made: each pasted component with
/// its occurrence in the active component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PastedComponents {
    pub occurrences: Vec<(ComponentUid, OccurrenceUid)>,
}

/// A chosen occurrence.
struct Chosen {
    path: Vec<OccurrenceUid>,
    component: ComponentUid,
    /// Where it is in the design now.
    at: Transform,
}

/// The names of what a note is about, the first ones when there are many.
fn listed(names: &BTreeSet<String>) -> String {
    const SHOWN: usize = 5;
    let first: Vec<&str> = names.iter().take(SHOWN).map(String::as_str).collect();
    match names.len().saturating_sub(SHOWN) {
        0 => first.join(", "),
        more => format!("{} and {more} more", first.join(", ")),
    }
}

impl DocState {
    /// The components placed in `component` taken out into `parent`, which
    /// holds `component` at `placed`, at the same placements; `component`
    /// then goes. The features it held (one that makes a copied component
    /// with its sketch, sheet rules that the copied features use) go into
    /// `parent` too. Returns the components with their occurrences.
    fn take_out_of(
        &mut self,
        component: ComponentUid,
        placed: OccurrenceUid,
        parent: ComponentUid,
    ) -> Result<Vec<(ComponentUid, OccurrenceUid)>, ModelError> {
        let made: Vec<(ComponentUid, OccurrenceUid)> = self
            .assembly
            .children(component)
            .map(|o| (o.component, o.uid))
            .collect();
        if made.is_empty() {
            return Err(invalid(
                "the copy has no components: copy the components again",
            ));
        }
        let mut ways = Vec::new();
        for at in self.assembly.paths_to(parent) {
            for (_, occurrence) in &made {
                let old = [&at[..], &[placed, *occurrence]].concat();
                ways.push((old, [&at[..], &[*occurrence]].concat()));
            }
        }
        let stuck = super::reparent::follow_moved_down(self, &ways, &BTreeSet::new());
        if !stuck.is_empty() {
            return Err(invalid(format!(
                "the components cannot be pasted: {}",
                stuck.join("; ")
            )));
        }
        for (_, occurrence) in &made {
            if let Some(o) = self.assembly.occurrence_mut(*occurrence) {
                o.parent = parent;
            }
        }
        for entry in &mut self.features {
            if entry.component == component {
                Arc::make_mut(entry).component = parent;
            }
        }
        self.delete_components(BTreeSet::from([component]));
        Ok(made)
    }
}

impl<K: Kernel> Document<K> {
    /// The feature of the root that made `component` with the features of
    /// the root it uses, directly or through each other, for a copy in
    /// another design. Empty when none made it, when it made several
    /// components, and when one of the features it uses is in another
    /// component or makes bodies (`shaping`): they would bring more of the
    /// design along than the component.
    fn maker_with_inputs(
        &self,
        component: ComponentUid,
        shaping: &BTreeSet<FeatureUid>,
    ) -> BTreeSet<FeatureUid> {
        let none = BTreeSet::new();
        let Some(def) = self.state.assembly.component(component) else {
            return none;
        };
        let (Some(maker), None) = (def.created_by, def.created_for) else {
            return none;
        };
        let mut needed = BTreeSet::from([maker]);
        let mut todo = vec![maker];
        while let Some(uid) = todo.pop() {
            let Some(entry) = self.state.entry(uid) else {
                return none;
            };
            let fits = entry.component.is_root()
                && (uid == maker || !shaping.contains(&uid))
                && crate::joints::referenced_occurrences(&entry.def).is_empty();
            if !fits {
                return none;
            }
            for used in &entry.def.references().features {
                if needed.insert(*used) {
                    todo.push(*used);
                }
            }
        }
        needed
    }

    /// Copy of components with their history for another design
    /// (mitcad#8101, see the module): the occurrences at `occurrences`
    /// (paths from the root), one inside another chosen one with that one
    /// only. Nothing changes. Refused when nothing is chosen and for an
    /// occurrence the design does not have.
    pub fn copy_components(
        &self,
        occurrences: &[Vec<OccurrenceUid>],
    ) -> Result<CopiedComponents, ModelError> {
        if occurrences.is_empty() {
            return Err(invalid("choose the components to copy"));
        }
        let a = &self.state.assembly;
        let mut chosen: Vec<Chosen> = Vec::new();
        for path in occurrences {
            if path.is_empty() {
                return Err(invalid(
                    "the design itself is not placed in it: choose components in it to copy",
                ));
            }
            let component = crate::joints::path_component(a, ComponentUid::ROOT, path)
                .map_err(|_| invalid("a component to copy is not in the design any more"))?;
            let inside = occurrences
                .iter()
                .any(|other| other.len() < path.len() && path.starts_with(other));
            if !inside && !chosen.iter().any(|c| c.path == *path) {
                chosen.push(Chosen {
                    path: path.clone(),
                    component,
                    at: self.path_transform(path),
                });
            }
        }
        // The components that come along: the chosen ones and everything
        // placed in them.
        let mut inside: BTreeSet<ComponentUid> = chosen.iter().map(|c| c.component).collect();
        let mut todo: Vec<ComponentUid> = inside.iter().copied().collect();
        while let Some(c) = todo.pop() {
            for o in a.children(c) {
                if inside.insert(o.component) {
                    todo.push(o.component);
                }
            }
        }
        if inside
            .iter()
            .any(|c| a.component(*c).is_some_and(|c| c.in_place))
        {
            return Err(invalid(
                "a component of the assembly around the design is only shown here: open that \
                 assembly to copy it",
            ));
        }
        let held = self.held_sides();
        // (What the copy links comes without the link.)
        let own = self.unlinked().owned();
        let masses_left = own.left_out(|c| inside.contains(&c));
        let mut state = own.state.into_owned();
        state.assembly.active = ComponentUid::ROOT;
        state.drawings.retain(|d| inside.contains(&d.component));

        // The chosen ones in the root, and every reference that leads to
        // them, also through another placement, with them.
        let tops: Vec<OccurrenceUid> = chosen
            .iter()
            .map(|c| state.assembly.place(c.component, ComponentUid::ROOT, c.at))
            .collect();
        let mut ways: Vec<(Vec<OccurrenceUid>, Vec<OccurrenceUid>)> = Vec::new();
        for (i, (c, top)) in chosen.iter().zip(&tops).enumerate() {
            ways.push((c.path.clone(), vec![*top]));
            if chosen[..i].iter().any(|b| b.component == c.component) {
                continue;
            }
            for path in a.paths_to(c.component) {
                if !chosen.iter().any(|b| path.starts_with(&b.path)) {
                    ways.push((path, vec![*top]));
                }
            }
        }
        // The features that make or change bodies.
        let shaping: BTreeSet<FeatureUid> = self
            .result
            .results
            .iter()
            .filter(|r| r.output.as_ref().is_some_and(|o| !o.changes.is_empty()))
            .map(|r| r.uid)
            .collect();
        // The features around the chosen components that make one of them
        // come along with their sketches and construction geometry.
        let mut brought: BTreeSet<FeatureUid> = BTreeSet::new();
        for c in chosen.iter().filter(|c| c.path.len() == 1) {
            brought.extend(self.maker_with_inputs(c.component, &shaping));
        }
        let others: BTreeSet<FeatureUid> = state
            .features
            .iter()
            .filter(|f| !inside.contains(&f.component))
            .map(|f| f.uid)
            .collect();
        let stuck = super::reparent::follow_moved_down(&mut state, &ways, &others);
        if !stuck.is_empty() {
            return Err(invalid(format!(
                "the components cannot be copied with their features: {}",
                stuck.join("; ")
            )));
        }

        // What goes: the features outside (sheet rules stay for the
        // features that use them), what refers to something outside, and
        // what needs either.
        let comes: BTreeSet<OccurrenceUid> = state
            .assembly
            .occurrences
            .iter()
            .filter(|o| inside.contains(&o.parent) || tops.contains(&o.uid))
            .map(|o| o.uid)
            .collect();
        let leads_out = |f: &FeatureEntry| {
            crate::joints::referenced_occurrences(&f.def)
                .iter()
                .any(|o| !comes.contains(o))
                || f.def
                    .links()
                    .iter()
                    .any(|l| l.is_read() && l.link.source.0.is_empty())
        };
        let mut gone: BTreeSet<FeatureUid> = state
            .features
            .iter()
            .filter(|f| {
                if inside.contains(&f.component) {
                    leads_out(f)
                } else {
                    !matches!(f.def, FeatureDef::SheetRules(_)) && !brought.contains(&f.uid)
                }
            })
            .map(|f| f.uid)
            .collect();
        // The components whose bodies a feature left out makes or changes
        // come as bodies.
        let mut as_bodies: BTreeSet<ComponentUid> = BTreeSet::new();
        for result in &self.result.results {
            let Some(output) = &result.output else {
                continue;
            };
            if others.contains(&result.uid) && !brought.contains(&result.uid) {
                as_bodies.extend(
                    output
                        .changes
                        .heads()
                        .iter()
                        .filter_map(|head| match head {
                            ChangeHead::Set(body, _) => self.body_component(*body),
                            ChangeHead::Remove(_) => None,
                        })
                        .filter(|c| inside.contains(c)),
                );
            }
        }
        // Occurrences that a move left out placed keep where they are, and
        // lose their other moves.
        let mut loose: BTreeSet<OccurrenceUid> = BTreeSet::new();
        loop {
            gone.extend(state.dependents(&gone));
            let before = (gone.len(), loose.len(), as_bodies.len());
            for f in state
                .features
                .iter()
                .filter(|f| inside.contains(&f.component))
            {
                let moved: Vec<OccurrenceUid> = match &f.def {
                    FeatureDef::MoveOccurrence(m) => m.occurrences.clone(),
                    FeatureDef::CapturePosition(c) => {
                        c.positions.iter().map(|p| p.occurrence).collect()
                    }
                    _ => Vec::new(),
                };
                if gone.contains(&f.uid) {
                    loose.extend(moved);
                    if shaping.contains(&f.uid) {
                        as_bodies.insert(f.component);
                    }
                } else if as_bodies.contains(&f.component)
                    || moved.iter().any(|o| loose.contains(o))
                {
                    gone.insert(f.uid);
                }
            }
            if before == (gone.len(), loose.len(), as_bodies.len()) {
                break;
            }
        }
        // One that comes as bodies needs no feature that makes it.
        let mut used: BTreeSet<FeatureUid> = BTreeSet::new();
        for c in chosen.iter().filter(|c| c.path.len() == 1) {
            if !as_bodies.contains(&c.component) {
                used.extend(self.maker_with_inputs(c.component, &shaping));
            }
        }
        gone.extend(brought.difference(&used));
        let mut notes = Vec::new();
        let names: BTreeSet<String> = as_bodies.iter().map(|c| a.name(*c)).collect();
        if !names.is_empty() {
            notes.push(format!(
                "copied as bodies, without their features, which need something outside the \
                 copied components: {}",
                listed(&names)
            ));
        }
        let names: BTreeSet<String> = state
            .features
            .iter()
            .filter(|f| gone.contains(&f.uid))
            .filter(|f| inside.contains(&f.component) && !as_bodies.contains(&f.component))
            .map(|f| f.name.clone())
            .collect();
        if !names.is_empty() {
            notes.push(format!(
                "left out, as they need something outside the copied components: {}",
                listed(&names)
            ));
        }
        // The assembly around them has the joints between two chosen ones.
        let between: BTreeSet<String> = self
            .state
            .features
            .iter()
            .filter(|f| others.contains(&f.uid) && held.places(f.uid))
            .filter(|f| {
                let used = crate::joints::referenced_occurrences(&f.def);
                let joined = chosen
                    .iter()
                    .filter(|c| c.path.last().is_some_and(|o| used.contains(o)));
                joined.count() > 1
            })
            .map(|f| f.name.clone())
            .collect();
        if !between.is_empty() {
            notes.push(format!(
                "left out, as they join the copied components to each other in the assembly \
                 around them (copy that assembly to keep them): {}",
                listed(&between)
            ));
        }
        let mut snapshots = Vec::with_capacity(as_bodies.len());
        for c in &as_bodies {
            snapshots.push((*c, self.component_snapshot(*c)?));
        }

        // Where the joints and moves that go had put things, they stay; so
        // do the occurrences that a pattern left out made.
        state.hold_sides(gone.iter().copied(), &BTreeSet::new(), &held);
        for o in &mut state.assembly.occurrences {
            let patterned = o
                .pattern
                .as_ref()
                .is_some_and(|p| gone.contains(&p.feature));
            if !inside.contains(&o.parent) || !(patterned || loose.contains(&o.uid)) {
                continue;
            }
            if let Some(now) = self.placement(o.uid) {
                o.transform = now;
                o.pattern = None;
            }
        }
        for (c, top) in chosen.iter().zip(&tops) {
            let flexible = c
                .path
                .last()
                .and_then(|o| state.assembly.occurrence(*o))
                .and_then(|o| o.flexible.clone());
            if let Some(o) = state.assembly.occurrence_mut(*top) {
                o.flexible = flexible;
            }
        }
        for c in &as_bodies {
            if let Some(def) = state.assembly.component_mut(*c) {
                def.created_by = None;
                def.created_for = None;
            }
        }
        // The names and masses of the bodies that stand for features.
        let full = state.clone();
        state
            .assembly
            .occurrences
            .retain(|o| comes.contains(&o.uid));
        state.remove_features(&gone);
        state
            .assembly
            .components
            .retain(|c| inside.contains(&c.uid));
        // An automatic cut keeps no place of what it cut elsewhere.
        for entry in &mut state.features {
            let elsewhere = entry.def.stored_cut_scope().is_some_and(|scope| {
                scope
                    .frames
                    .iter()
                    .any(|f| f.occurrence.0.iter().any(|o| !comes.contains(o)))
            });
            if elsewhere && let Some(Some(scope)) = Arc::make_mut(entry).def.cut_scope_mut() {
                scope
                    .frames
                    .retain(|f| f.occurrence.0.iter().all(|o| comes.contains(o)));
            }
        }
        state.drop_gone_exclusions();
        for (c, snapshot) in snapshots {
            let name = a.name(c);
            let copies = state.add_snapshot(snapshot, &name, c)?;
            let path = crate::links::first_path(&state.assembly, c, None).map_err(invalid)?;
            state.keep_body_choices(&full, &copies, (c, c), &path, &path, &BTreeMap::new());
        }
        // What is drawn or written on what is left out goes with it.
        let left_out = state.drop_items_of_parts_gone(
            &CopiedItems {
                images: self
                    .state
                    .image_references
                    .iter()
                    .map(|i| i.name.clone())
                    .collect(),
                decals: self.state.decals.iter().map(|d| d.name.clone()).collect(),
                annotations: self
                    .state
                    .annotations
                    .iter()
                    .map(|a| a.name.clone())
                    .collect(),
                accepted_overlaps: self.state.accepted_overlaps.iter().map(|o| o.id).collect(),
                ..CopiedItems::default()
            },
            &BTreeSet::new(),
        );
        notes.extend(left_out.and(masses_left).lines());
        let made: BTreeSet<FeatureUid> = state.features.iter().map(|f| f.uid).collect();
        let assembly = state.assembly.clone();
        let there = |path: &[OccurrenceUid]| path.iter().all(|o| assembly.occurrence(*o).is_some());
        state.mass_overrides.retain(|target, _| match target {
            MassTarget::Body(body) => made.contains(&body.feature),
            MassTarget::BodyAt(body, path) => made.contains(&body.feature) && there(path),
            MassTarget::Component(c) => inside.contains(c),
            MassTarget::Occurrence(path) => there(path),
        });
        Ok(CopiedComponents {
            design: crate::file::single_file(&state),
            folder: self.source_directory(),
            names: chosen
                .iter()
                .filter_map(|c| c.path.last())
                .map(|o| a.occurrence_name(*o))
                .collect(),
            notes,
        })
    }

    /// Paste New of components copied from another design (mitcad#8101, see
    /// the module): independent copies of `copied` with their history in
    /// the active component, at the timeline marker, placed as they were in
    /// the design copied from, in one undo step. Refused when the active
    /// component cannot be changed and when the copy cannot be read.
    pub fn paste_components(
        &mut self,
        copied: &CopiedComponents,
    ) -> Result<PastedComponents, ModelError> {
        let parent = self.state.assembly.active;
        self.state.editable(parent)?;
        let folder = copied.folder.as_deref();
        let file = folder
            .unwrap_or_else(|| Path::new(""))
            .join("copied components.mitcad");
        let (source, _) = crate::file::load_state_at(&copied.design, &file).map_err(|e| {
            invalid(format!(
                "the copied components could not be read ({e}): copy them again"
            ))
        })?;
        let drawings_before = self.state.drawings.len();
        let base = self.source_directory();
        let (occurrences, left_out) = self.apply(|state| {
            let position = state.marker;
            // Only for the copy: gone again below.
            let holder = state.assembly.create(Some("Pasted components"), None);
            let placed = state.assembly.place(holder, parent, Transform::IDENTITY);
            let (_, copy) = state.copy_component_mapped(
                &source,
                &[],
                holder,
                None,
                CopySource::Document(folder),
            )?;
            state.record_linked_views(drawings_before, base.as_deref());
            let made = state.take_out_of(holder, placed, parent)?;
            for (_, occurrence) in &made {
                state.record_timeline_entry(position, TimelineEntryKind::PasteNew, *occurrence);
            }
            let label = match made.as_slice() {
                [(component, _)] => format!("Paste New {}", state.assembly.name(*component)),
                many => format!("Paste New {} Components", many.len()),
            };
            Ok((label, (made, copy.kept.left_out)))
        })?;
        self.link_messages.extend(copied.notes.iter().cloned());
        self.link_messages.extend(left_out.lines());
        Ok(PastedComponents { occurrences })
    }
}
