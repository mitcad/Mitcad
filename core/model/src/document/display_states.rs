// SPDX-License-Identifier: MIT
//! Display States (mitcad#5530, GitHub mitcad/Mitcad#1759): the display
//! saved under a name in the design file, so that everyone who opens the
//! design can bring it back in one click. A state keeps View › Show's
//! kinds, those of each occurrence, the folders' eyes, Isolate, the Origin
//! folder's light bulb and the light bulbs of the features, bodies and
//! occurrences. Saving, applying, renaming and deleting one is an undo step
//! that recomputes nothing, as the named views (`views.rs`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::display::{DisplayState, HiddenFolders, HiddenKinds, Isolated, instance_shown};
use super::{BodyAttributes, ComponentCopy, DocState, Document, InstanceView, ModelError, invalid};
use crate::assembly::Assembly;
use crate::drawing::def::Subject;
use crate::drawing::shared::Shared;
use crate::features::is_false;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;

/// A display saved under a name (mitcad#5530).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedDisplay {
    pub name: String,
    /// The root's Origin folder's light bulb.
    #[serde(default, skip_serializing_if = "is_false")]
    pub origin: bool,
    /// What the view was isolated to; none: nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub isolated: Vec<Isolated>,
    /// View › Show's kinds hidden in the whole design.
    #[serde(default, skip_serializing_if = "HiddenKinds::is_default")]
    pub hidden: HiddenKinds,
    /// View › Show's kinds hidden in occurrences and below them, by path.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scoped: BTreeMap<String, HiddenKinds>,
    /// The folders the components' eyes hide.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<ComponentUid, HiddenFolders>,
    /// The light bulb of every feature that has one, shown or not.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub features: BTreeMap<FeatureUid, bool>,
    /// The light bulb of every body, shown or not.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bodies: BTreeMap<BodyUid, bool>,
    /// The light bulb of every occurrence, shown or not.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub occurrences: BTreeMap<OccurrenceUid, bool>,
}

impl SavedDisplay {
    /// Why the state cannot be kept, if it cannot.
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("the display state needs a name".to_owned());
        }
        Ok(())
    }

    /// The display as it is now, under `name`.
    fn capture(name: String, state: &DocState, bodies: &[BodyUid]) -> Self {
        let display = &state.display;
        let used = state.used_sketches();
        let features = state
            .features
            .iter()
            .filter_map(|entry| {
                state
                    .feature_shown(entry, &used)
                    .map(|shown| (entry.uid, shown))
            })
            .collect();
        let bodies = bodies
            .iter()
            .map(|uid| {
                let shown = state.body_attributes.get(uid).is_none_or(|a| a.visible);
                (*uid, shown)
            })
            .collect();
        let occurrences = state
            .assembly
            .occurrences
            .iter()
            .map(|o| (o.uid, o.visible))
            .collect();
        Self {
            name,
            origin: display.origin,
            isolated: display.isolated.clone(),
            hidden: display.hidden,
            scoped: display.scoped.clone(),
            folders: display.folders.clone(),
            features,
            bodies,
            occurrences,
        }
    }

    /// Puts the saved display into `state`: the display as saved, and the
    /// light bulbs of the features, bodies and occurrences that are still
    /// there. What was added after the state was saved keeps its own light
    /// bulb. A body or an occurrence whose light bulb changes stops
    /// following its Show When, as when its light bulb is clicked.
    fn put(&self, state: &mut DocState) {
        let changed = self.put_shown(
            &mut state.display,
            &mut state.body_attributes,
            &mut state.assembly,
        );
        for uid in changed {
            state.bindings.occurrence_visible_when.remove(&uid);
        }
        let used = state.used_sketches();
        for (uid, shown) in &self.features {
            let Some(default) = state.entry(*uid).and_then(|entry| {
                state
                    .feature_shown(entry, &used)
                    .map(|_| DocState::shown_by_default(entry, &used))
            }) else {
                continue; // gone, or no light bulb of its own now
            };
            if *shown == default {
                state.feature_visibility.remove(uid);
            } else {
                state.feature_visibility.insert(*uid, *shown);
            }
        }
    }

    /// The part of [`SavedDisplay::put`] that decides which bodies show
    /// (mitcad#5538): the display as saved and the light bulbs of the
    /// bodies and occurrences that are still there, put into `display`,
    /// `bodies` and `assembly` (the document's, or copies of them). The
    /// occurrences whose light bulbs changed, whose Show When stops.
    fn put_shown(
        &self,
        display: &mut DisplayState,
        bodies: &mut BTreeMap<BodyUid, BodyAttributes>,
        assembly: &mut Assembly,
    ) -> Vec<OccurrenceUid> {
        display.origin = self.origin;
        display.isolated = self.isolated.clone();
        display.hidden = self.hidden;
        display.scoped = self.scoped.clone();
        display.folders = self.folders.clone();
        for (uid, shown) in &self.bodies {
            let mut attributes = bodies.get(uid).cloned().unwrap_or_default();
            if attributes.visible == *shown {
                continue;
            }
            attributes.visible = *shown;
            attributes.visible_when = None;
            if attributes.is_default() {
                bodies.remove(uid);
            } else {
                bodies.insert(*uid, attributes);
            }
        }
        let mut changed = Vec::new();
        for (uid, shown) in &self.occurrences {
            let Some(occurrence) = assembly.occurrence_mut(*uid) else {
                continue;
            };
            if occurrence.visible == *shown {
                continue;
            }
            occurrence.visible = *shown;
            changed.push(*uid);
        }
        changed
    }
}

impl SavedDisplay {
    /// What it keeps of a component's features, bodies, occurrences and
    /// folders, kept of their copies too (Make Unique, mitcad#6508): the
    /// state shows and hides the copy's parts as the original's, which
    /// stay placed elsewhere. `components` gives each copied component's
    /// copy.
    pub(super) fn keep_for_copy(
        &mut self,
        copy: &ComponentCopy,
        components: &BTreeMap<ComponentUid, ComponentUid>,
    ) {
        let features: Vec<_> = self
            .features
            .iter()
            .filter_map(|(of, shown)| Some((*copy.features.get(of)?, *shown)))
            .collect();
        self.features.extend(features);
        let bodies: Vec<_> = self
            .bodies
            .iter()
            .filter_map(|(of, shown)| {
                let feature = *copy.features.get(&of.feature)?;
                Some((BodyUid::new(feature, of.index), *shown))
            })
            .collect();
        self.bodies.extend(bodies);
        let occurrences: Vec<_> = self
            .occurrences
            .iter()
            .filter_map(|(of, shown)| Some((*copy.occurrences.get(of)?, *shown)))
            .collect();
        self.occurrences.extend(occurrences);
        let folders: Vec<_> = self
            .folders
            .iter()
            .filter_map(|(of, hidden)| Some((*components.get(of)?, *hidden)))
            .collect();
        self.folders.extend(folders);
    }
}

impl DocState {
    /// What the Display States keep of the body `old` is that of `new`,
    /// which took its place in its component (Convert to Features,
    /// mitcad#6311): its light bulb, and its place among the items the view
    /// was isolated to.
    #[doc(hidden)]
    pub fn replace_display_body(&mut self, old: BodyUid, new: BodyUid) {
        for saved in &mut self.display_states {
            if let Some(shown) = saved.bodies.remove(&old) {
                saved.bodies.insert(new, shown);
            }
            let mut replaced = false;
            for item in &mut saved.isolated {
                if item.body == Some(old) {
                    item.body = Some(new);
                    replaced = true;
                }
            }
            if replaced {
                // In the order Isolate keeps them.
                saved.isolated.sort();
            }
        }
    }
}

impl DocState {
    /// The Display States that hide the origins of a component hide those
    /// of the component that takes its place (Replace Component and a change
    /// of options, mitcad#7607): `stand_ins` gives each component of the
    /// replacement with the one it stands for, before the occurrences place
    /// it. The replaced component's own setting stays, for its other
    /// occurrences. A component that was in the design when a state was
    /// saved (one of its occurrences is in it) keeps that state's setting.
    pub(super) fn keep_hidden_origins(&mut self, stand_ins: &[(ComponentUid, ComponentUid)]) {
        let occurrences = &self.assembly.occurrences;
        let mut states = std::mem::take(&mut self.display_states);
        for saved in &mut states {
            let known: BTreeSet<ComponentUid> = occurrences
                .iter()
                .filter(|o| saved.occurrences.contains_key(&o.uid))
                .map(|o| o.component)
                .collect();
            for (new, old) in stand_ins {
                if known.contains(new) {
                    continue;
                }
                // Hidden as a library's too, and shown by the user's choice
                // (mitcad#7679).
                let hidden = self.origins_hidden(&saved.folders, *old);
                let chosen = saved.folders.get(old).and_then(|f| f.origins).is_some();
                if hidden || chosen {
                    self.choose_origins(&mut saved.folders, *new, hidden);
                }
            }
        }
        self.display_states = states;
    }
}

/// What names a Display State besides the named views (mitcad#5538): the
/// render shots and the drawing views that show by it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayStateUsers {
    /// The shots' names.
    pub shots: Vec<String>,
    /// Each drawing view: its drawing's name and the view's id.
    pub drawing_views: Vec<(String, u32)>,
}

impl<K: Kernel> Document<K> {
    /// The Display States in the order they were saved.
    pub fn display_states(&self) -> &[SavedDisplay] {
        &self.state.display_states
    }

    /// Saves the display as it is now as a Display State. A state of the
    /// same name is replaced when `replace` is set, else refused. Without
    /// a name it is `DisplayState1`, `DisplayState2`, ... (the next free
    /// number). Returns the name. An undo step (`Add Display State
    /// Review`, `Change Display State Review`) unless nothing changes.
    pub fn add_display_state(&mut self, name: &str, replace: bool) -> Result<String, ModelError> {
        let mut name = name.trim().to_owned();
        if name.is_empty() {
            name = (1..)
                .map(|n| format!("DisplayState{n}"))
                .find(|free| !self.state.display_states.iter().any(|s| &s.name == free))
                .expect("a free name");
        }
        let bodies: Vec<BodyUid> = self.bodies().iter().map(|b| b.uid).collect();
        let saved = SavedDisplay::capture(name.clone(), &self.state, &bodies);
        saved.check().map_err(invalid)?;
        let existing = self.display_state_index(&name).ok();
        if existing.is_some() && !replace {
            return Err(invalid(format!("a display state {name} exists")));
        }
        if existing.is_some_and(|i| self.state.display_states[i] == saved) {
            return Ok(name);
        }
        let label = match existing {
            Some(_) => format!("Change Display State {name}"),
            None => format!("Add Display State {name}"),
        };
        self.apply_with(|state| {
            match existing {
                Some(i) => state.display_states[i] = saved,
                None => state.display_states.push(saved),
            }
            Ok((label, (), false))
        })?;
        Ok(name)
    }

    /// Brings a Display State back: one undo step (`Apply Display State
    /// Review`) unless the display is already so.
    pub fn apply_display_state(&mut self, name: &str) -> Result<(), ModelError> {
        let i = self.display_state_index(name)?;
        let saved = self.state.display_states[i].clone();
        let mut next = self.state.clone();
        saved.put(&mut next);
        if next.display == self.state.display
            && next.feature_visibility == self.state.feature_visibility
            && next.body_attributes == self.state.body_attributes
            && next.assembly.occurrences == self.state.assembly.occurrences
        {
            return Ok(());
        }
        let label = format!("Apply Display State {name}");
        self.apply_with(|state| {
            saved.put(state);
            Ok((label, (), false))
        })
    }

    /// Renames a Display State: an undo step (`Rename Display State
    /// Review`); the named views that bring it, and the render shots and
    /// drawing views that show by it (mitcad#5538), follow.
    pub fn rename_display_state(&mut self, name: &str, new_name: &str) -> Result<(), ModelError> {
        let i = self.display_state_index(name)?;
        let new_name = new_name.trim();
        if new_name.is_empty() {
            return Err(invalid("the display state needs a name"));
        }
        if new_name == name {
            return Ok(());
        }
        if self.display_state_index(new_name).is_ok() {
            return Err(invalid(format!("a display state {new_name} exists")));
        }
        let label = format!("Rename Display State {name}");
        let (old, new_name) = (name.to_owned(), new_name.to_owned());
        self.apply_with(|state| {
            state.display_states[i].name = new_name.clone();
            for view in &mut state.named_views {
                if view.display_state.as_deref() == Some(old.as_str()) {
                    view.display_state = Some(new_name.clone());
                }
            }
            for shot in &mut state.render.shots {
                if shot.display_state.as_deref() == Some(old.as_str()) {
                    shot.display_state = Some(new_name.clone());
                }
            }
            // Only the sheets that name it are copied (mitcad#4828).
            for drawing in &mut state.drawings {
                Shared::change(drawing, |drawing| {
                    drawing.change_sheets(|sheet| {
                        let mut changed = false;
                        for view in &mut sheet.views {
                            if let Some(Subject::DisplayState { name }) = &mut view.subject
                                && *name == old
                            {
                                name.clone_from(&new_name);
                                changed = true;
                            }
                        }
                        changed
                    })
                });
            }
            Ok((label, (), false))
        })
    }

    /// Deletes a Display State: an undo step (`Delete Display State
    /// Review`); the named views that brought it keep their cameras alone.
    /// The render shots and drawing views that show by it keep its name
    /// (mitcad#5538, [`Document::display_state_users`]): they show the
    /// design's display with a warning until a state of that name is
    /// saved again, or another state or none is chosen for them.
    pub fn delete_display_state(&mut self, name: &str) -> Result<(), ModelError> {
        let i = self.display_state_index(name)?;
        let label = format!("Delete Display State {name}");
        let old = name.to_owned();
        self.apply_with(|state| {
            state.display_states.remove(i);
            for view in &mut state.named_views {
                if view.display_state.as_deref() == Some(old.as_str()) {
                    view.display_state = None;
                }
            }
            Ok((label, (), false))
        })
    }

    /// The Display State of that name, if the design has one.
    pub fn display_state(&self, name: &str) -> Option<&SavedDisplay> {
        self.state.display_states.iter().find(|s| s.name == name)
    }

    fn display_state_index(&self, name: &str) -> Result<usize, ModelError> {
        self.state
            .display_states
            .iter()
            .position(|s| s.name == name)
            .ok_or_else(|| invalid(format!("there is no display state {name}")))
    }

    // A Display State chosen for a render, a drawing view or an export
    // without applying it (mitcad#5538): the bodies it shows worked out on
    // copies of the display and the light bulbs, the document unchanged.

    /// Every placement as the `instances` query lists it, `visible` as the
    /// Display State `name` puts the light bulbs, the folders' eyes and
    /// View › Show's kinds, and the state's isolation
    /// ([`Document::isolation`]); nothing of the document changes and no
    /// undo step is made. Refused when there is no such state.
    pub fn display_state_view(
        &self,
        name: &str,
    ) -> Result<(Vec<InstanceView>, Vec<Isolated>), ModelError> {
        let saved = &self.state.display_states[self.display_state_index(name)?];
        let mut display = self.state.display.clone();
        let mut bodies = self.state.body_attributes.clone();
        let mut assembly = self.state.assembly.clone();
        saved.put_shown(&mut display, &mut bodies, &mut assembly);
        let isolation = self.isolation_of(&display.isolated);
        Ok((self.instances_with(&assembly, &bodies, &display), isolation))
    }

    /// The placements the Display State `name` shows (mitcad#5538): those
    /// [`Document::shown_instances`] would give once the state is applied
    /// ([`Document::apply_display_state`]), without applying it. What a
    /// render shot, a drawing view and File › Export's Visible bodies that
    /// name the state show; refused when there is no such state.
    pub fn display_state_instances(&self, name: &str) -> Result<Vec<InstanceView>, ModelError> {
        let (instances, isolation) = self.display_state_view(name)?;
        Ok(instances
            .into_iter()
            .filter(|i| instance_shown(&isolation, i))
            .collect())
    }

    /// The render shots and drawing views that show by the Display State
    /// `name` (mitcad#5538), whether it is there or not.
    pub fn display_state_users(&self, name: &str) -> DisplayStateUsers {
        let shots = self
            .state
            .render
            .shots
            .iter()
            .filter(|shot| shot.display_state.as_deref() == Some(name))
            .map(|shot| shot.name.clone())
            .collect();
        let mut drawing_views = Vec::new();
        for drawing in &self.state.drawings {
            for sheet in &drawing.sheets {
                for view in &sheet.views {
                    if matches!(&view.subject, Some(Subject::DisplayState { name: n }) if n == name)
                    {
                        drawing_views.push((drawing.name.clone(), view.id));
                    }
                }
            }
        }
        DisplayStateUsers {
            shots,
            drawing_views,
        }
    }
}
