// SPDX-License-Identifier: MIT
//! Hidden parents of new content (mitcad#1995, GitHub mitcad/Mitcad#430):
//! a component placed only under hidden occurrences cannot be seen, its
//! own light bulb and its occurrence's on or not. What a command adds there
//! (a new component, an inserted design, an import, a new body) would not
//! show, with no word why; the commands that add content show those
//! occurrences again in their own undo step (`model-api`'s
//! `run_checked_action`, which merges it into the command's step).
//!
//! A component is in sight when it is the root or one of its occurrences
//! has every occurrence on its path from the root shown. Out of sight, the
//! hidden occurrences on the path of its first placement hide it: those are
//! shown, the outermost first. One that follows a Show When condition
//! (mitcad#800) keeps it: setting its value by hand would drop the
//! condition, which the user set on purpose.
//!
//! An isolation hides the same way (mitcad#4050, Cloud #1527): new content
//! outside the isolated occurrences and bodies would not be drawn, so
//! [`Document::isolate_new_content`] adds it to the isolation, also in the
//! command's undo step.

use std::collections::BTreeSet;

use super::display::{Isolated, isolation_shows, path_uids};
use super::{Document, ModelError};
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// Whether a component can be seen: the root, or one of its placements
    /// with every occurrence on its path from the root shown.
    pub fn component_in_sight(&self, component: ComponentUid) -> bool {
        self.assembly().components_in_sight().contains(&component)
    }

    /// The hidden occurrences that keep a component out of sight, the
    /// outermost first, its own occurrence last when it is hidden itself:
    /// those on the path of its first placement. None when it is in sight.
    pub fn hiding_occurrences(&self, component: ComponentUid) -> Vec<OccurrenceUid> {
        if self.component_in_sight(component) {
            return Vec::new();
        }
        let a = self.assembly();
        a.paths_to(component)
            .first()
            .map(|path| {
                path.iter()
                    .copied()
                    .filter(|o| {
                        a.occurrence(*o)
                            .is_some_and(|occurrence| !occurrence.visible)
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Shows the occurrences of `existing` that keep the components out of
    /// sight, in one undo step (`Show Fairlead:1`), and returns them; none
    /// (and no step) when every component is in sight. Occurrences that
    /// follow a Show When condition stay as they are, and so do those not
    /// in `existing`: what the command itself made hidden (an import's
    /// hidden parts) is its own.
    pub fn show_hiding_occurrences(
        &mut self,
        components: &[ComponentUid],
        existing: &BTreeSet<OccurrenceUid>,
    ) -> Result<Vec<OccurrenceUid>, ModelError> {
        let mut shown: Vec<OccurrenceUid> = Vec::new();
        // (Once for all of them: an import can bring thousands, mitcad#8130.)
        let in_sight = self.assembly().components_in_sight();
        for component in components.iter().filter(|c| !in_sight.contains(*c)) {
            for o in self.hiding_occurrences(*component) {
                let bound = self.state.bindings.occurrence_visible_when.contains_key(&o);
                if !bound && existing.contains(&o) && !shown.contains(&o) {
                    shown.push(o);
                }
            }
        }
        if shown.is_empty() {
            return Ok(shown);
        }
        let list = shown.clone();
        self.apply_with(move |state| {
            let names: Vec<String> = list
                .iter()
                .map(|o| state.assembly.occurrence_name(*o))
                .collect();
            for o in &list {
                if let Some(occurrence) = state.assembly.occurrence_mut(*o) {
                    occurrence.visible = true;
                }
            }
            Ok((format!("Show {}", names.join(", ")), (), false))
        })?;
        Ok(shown)
    }

    /// The bodies at the marker, by id: what a command adds is told by
    /// the ones it did not have before (mitcad#1995).
    pub fn body_uids(&self) -> BTreeSet<BodyUid> {
        self.result.owners.keys().copied().collect()
    }

    /// New content joins an active isolation (mitcad#4050): of the new
    /// occurrences and bodies a command made, those the isolation leaves
    /// out of the view on every placement are added to it, in one undo
    /// step (`Isolate an item`), and returned as the isolation names them:
    /// an occurrence by its first path from the root, a body in the
    /// occurrence of its first placement (empty for the root's). Outer new
    /// occurrences go first, so that what is in them comes with them, and
    /// the bodies after the occurrences. None (and no step) while nothing
    /// is isolated or all of it is shown already.
    pub fn isolate_new_content(
        &mut self,
        occurrences: &[OccurrenceUid],
        bodies: &[BodyUid],
    ) -> Result<Vec<Isolated>, ModelError> {
        let mut items = self.isolation();
        if items.is_empty() {
            return Ok(Vec::new());
        }
        let mut added: Vec<Isolated> = Vec::new();
        {
            let a = self.assembly();
            let joined = |path: &[OccurrenceUid]| {
                path.iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("/")
            };
            // Each new occurrence with its paths from the root, the outer
            // ones (shorter first paths) first.
            let mut placed: Vec<Vec<Vec<OccurrenceUid>>> = occurrences
                .iter()
                .filter_map(|o| a.occurrence(*o).map(|occurrence| (*o, occurrence.parent)))
                .map(|(o, parent)| {
                    a.paths_to(parent)
                        .into_iter()
                        .map(|mut path| {
                            path.push(o);
                            path
                        })
                        .collect::<Vec<_>>()
                })
                .filter(|paths| !paths.is_empty())
                .collect();
            placed.sort_by_key(|paths| paths[0].len());
            for paths in placed {
                let shown = paths.iter().any(|path| {
                    items.iter().any(|item| {
                        item.body.is_none()
                            && path_uids(&item.occurrence)
                                .is_ok_and(|uids| !uids.is_empty() && path.starts_with(&uids))
                    })
                });
                if !shown {
                    let item = Isolated {
                        body: None,
                        occurrence: joined(&paths[0]),
                    };
                    items.push(item.clone());
                    added.push(item);
                }
            }
            for body in bodies {
                let Some(component) = self.body_component(*body) else {
                    continue;
                };
                let paths = a.paths_to(component);
                let Some(first) = paths.first() else {
                    continue;
                };
                if !paths
                    .iter()
                    .any(|path| isolation_shows(&items, *body, path))
                {
                    let item = Isolated {
                        body: Some(*body),
                        occurrence: joined(first),
                    };
                    items.push(item.clone());
                    added.push(item);
                }
            }
        }
        if added.is_empty() {
            return Ok(added);
        }
        let list = added.clone();
        self.apply_with(move |state| {
            state.display.isolated.extend(list);
            state.display.isolated.sort();
            state.display.isolated.dedup();
            Ok(("Isolate an item".to_owned(), (), false))
        })?;
        Ok(added)
    }
}
