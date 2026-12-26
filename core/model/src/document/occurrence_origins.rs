// SPDX-License-Identifier: MIT
//! The eye of an occurrence's Origin folder (mitcad#6001,
//! reference/assemblies.md "An occurrence's origin drawn by its eye"): a
//! component's origin drawn where one of its occurrences places it while
//! the component is not active, for positioning in an assembly. Kept per
//! occurrence path from the root (`O1/O4`), off by default, as display
//! state saved with the design: each change an undo step that recomputes
//! nothing, as the folders' eyes (`display.rs`). The component's own Show
//! Origins (`set_folder_visible`, folder `origins`) still gates it; the
//! application decides the rest (View › Show, the root's Origin folder,
//! the occurrence's light bulb, Isolate, the active component). The eyes
//! follow their occurrences through the commands that change the paths to
//! them (mitcad#6520, [`DocState::follow_occurrence_origins`]).

use super::display::path_uids;
use super::{DocState, Document, ModelError, invalid};
use crate::features::OccurrencePath;
use crate::kernel::Kernel;

impl DocState {
    /// The occurrences whose Origin folder's eye is on, with their paths as
    /// `change` changes them. One that leads to the root goes: its origin
    /// has a light bulb of its own.
    pub(super) fn follow_occurrence_origins(&mut self, change: &dyn Fn(&mut OccurrencePath)) {
        let shown = &mut self.display.occurrence_origins;
        if shown.is_empty() {
            return;
        }
        *shown = std::mem::take(shown)
            .into_iter()
            .filter_map(|text| {
                let Ok(uids) = path_uids(&text) else {
                    return Some(text);
                };
                let mut path = OccurrencePath(uids);
                change(&mut path);
                (!path.is_empty()).then(|| path.to_string())
            })
            .collect();
    }
}

impl<K: Kernel> Document<K> {
    /// Turns the eye of an occurrence's Origin folder on or off (`Show
    /// Origin of A:1`, `Hide Origin of A:1`) unless nothing changes. The
    /// occurrence is a path from the root by uids or names (`O1/O4`,
    /// `Arm:1/Pin:2`), or one occurrence by its uid or name while it is
    /// placed in one place only ([`Document::view_show_path`]). The root
    /// is refused: its origin has the Origin folder's light bulb
    /// ([`Document::set_origin_visible`]).
    pub fn set_occurrence_origin_visible(
        &mut self,
        occurrence: &str,
        visible: bool,
    ) -> Result<(), ModelError> {
        let path = self.view_show_path(occurrence)?;
        if path.is_empty() {
            return Err(invalid(
                "the design's own origin has the Origin folder's light bulb: give an occurrence",
            ));
        }
        let key = path
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("/");
        if self.state.display.occurrence_origins.contains(&key) == visible {
            return Ok(());
        }
        let name = self.assembly().path_name(&path);
        // Whole labels, each a message of its own (mitcad#1284).
        let label = if visible {
            format!("Show Origin of {name}")
        } else {
            format!("Hide Origin of {name}")
        };
        self.apply_with(|state| {
            if visible {
                state.display.occurrence_origins.insert(key);
            } else {
                state.display.occurrence_origins.remove(&key);
            }
            Ok((label, (), false))
        })
    }

    /// The occurrences whose Origin folder's eye is on (mitcad#6001) that
    /// are still in the design, each placed in the one before it: their
    /// paths from the root by uids (`O1/O4`), in order. A deleted
    /// occurrence's eye is left out (and comes back with an undo that brings
    /// the occurrence back).
    pub fn occurrence_origins_shown(&self) -> Vec<String> {
        let assembly = self.assembly();
        self.state
            .display
            .occurrence_origins
            .iter()
            .filter(|path| {
                path_uids(path).is_ok_and(|uids| {
                    !uids.is_empty() && assembly.find_path(path).is_some_and(|found| found == uids)
                })
            })
            .cloned()
            .collect()
    }
}
