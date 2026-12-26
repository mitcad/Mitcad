// SPDX-License-Identifier: MIT
//! Bodies and sketches the view does not pick (mitcad#3244, GitHub
//! mitcad/Mitcad#830): the Browser row's Selectable, off. The item stays
//! shown as its light bulb says; the view leaves its faces, edges,
//! vertices, profiles, curves and points out of the hover, clicks and
//! window selections, and the sketch tools leave the body's edges out of
//! their picks and snaps (`plane_geometry`). Each entry is one occurrence's
//! (empty for the root's), so another occurrence of the same component
//! stays selectable. Display state as Isolate's (`display.rs`): kept in the
//! design, each change an undo step that recomputes nothing.
//!
//! A component's row (mitcad#3292, GitHub mitcad/Mitcad#1059) has an entry
//! of its occurrence alone, neither a body nor a sketch: everything that
//! occurrence places, the occurrences inside it too, is left out, whatever
//! their own entries say; the other occurrences of the component stay as
//! they are.
//!
//! Turning that occurrence selectable again (mitcad#5140) also removes
//! every entry inside it, a body's or a sketch's in it and those of the
//! occurrences inside it, in the same undo step, so that the view picks all
//! it places again; turning it off adds its entry alone.
//!
//! The commands that move or copy bodies, sketches and occurrences take the
//! entries along (mitcad#6520, [`DocState::follow_unselectable`]): what the
//! view did not pick, it does not pick after them either. An item that
//! leaves an unselectable occurrence gets an entry of its own
//! ([`DocState::keep_unselectable`]).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::display::path_uids;
use super::{DocState, Document, ModelError, invalid};
use crate::features::{FeatureDef, OccurrencePath};
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::placed_references::About;

/// A body or a sketch the view does not pick, in the occurrence that
/// places it (empty for the root's), as the Browser names its row: exactly
/// one of `body` and `sketch`; or neither, with an occurrence, for all that
/// occurrence places (mitcad#3292).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unselectable {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<FeatureUid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub occurrence: String,
}

/// Whether a body placed at an occurrence path (empty for the root's) is
/// one the view does not pick.
pub(crate) fn body_unselectable(
    unselectable: &BTreeSet<Unselectable>,
    body: BodyUid,
    path: &[OccurrenceUid],
) -> bool {
    unselectable.iter().any(|item| {
        if item.is_occurrence() {
            // All an occurrence places, also through the ones inside it.
            return path_uids(&item.occurrence).is_ok_and(|uids| path.starts_with(&uids));
        }
        item.body == Some(body)
            && if item.occurrence.is_empty() {
                path.is_empty()
            } else {
                path_uids(&item.occurrence).is_ok_and(|uids| uids == path)
            }
    })
}

impl Unselectable {
    /// An entry of a whole occurrence (mitcad#3292): neither a body nor a
    /// sketch, with an occurrence path.
    pub fn is_occurrence(&self) -> bool {
        self.body.is_none() && self.sketch.is_none() && !self.occurrence.is_empty()
    }

    /// Whether this entry is inside the occurrence at `path` (mitcad#5140):
    /// the occurrence's own entry, a body's or a sketch's that it places, or
    /// any of those of an occurrence inside it. Never one of the root's, and
    /// never inside an empty path.
    pub fn within(&self, path: &[OccurrenceUid]) -> bool {
        !path.is_empty()
            && !self.occurrence.is_empty()
            && path_uids(&self.occurrence).is_ok_and(|uids| uids.starts_with(path))
    }

    /// Its occurrence as a path from the root; an empty one for an item of
    /// the root. None when it cannot be read.
    pub(super) fn path(&self) -> Option<OccurrencePath> {
        if self.occurrence.is_empty() {
            return Some(OccurrencePath::default());
        }
        path_uids(&self.occurrence).ok().map(OccurrencePath)
    }

    /// The body or the sketch it is about; None for a whole occurrence.
    pub(super) fn about(&self) -> Option<About> {
        self.body
            .map(About::Body)
            .or_else(|| self.sketch.map(About::Feature))
    }
}

impl DocState {
    /// The entries as `change` changes them (mitcad#6520). One that names
    /// nothing any more goes.
    pub(super) fn follow_unselectable(&mut self, change: &dyn Fn(&mut Unselectable)) {
        let entries = &mut self.display.unselectable;
        if entries.is_empty() {
            return;
        }
        *entries = std::mem::take(entries)
            .into_iter()
            .map(|mut entry| {
                change(&mut entry);
                entry
            })
            .filter(|entry| entry.about().is_some() || entry.is_occurrence())
            .collect();
    }

    /// Whether an occurrence on `path` is unselectable whole.
    pub(super) fn in_unselectable(&self, path: &[OccurrenceUid]) -> bool {
        self.display.unselectable.iter().any(|entry| {
            entry.is_occurrence() && entry.path().is_some_and(|at| path.starts_with(&at.0))
        })
    }

    /// Features and bodies that went from the occurrence `from` to `to`:
    /// those the view did not pick because an occurrence on `from` is
    /// unselectable have entries of their own at `to`.
    #[doc(hidden)]
    pub fn keep_unselectable(
        &mut self,
        features: &BTreeSet<FeatureUid>,
        bodies: &[BodyUid],
        from: &[OccurrenceUid],
        to: &[OccurrenceUid],
    ) {
        if !self.in_unselectable(from) || self.in_unselectable(to) {
            return;
        }
        let occurrence = OccurrencePath(to.to_vec()).to_string();
        let entry = |body, sketch| Unselectable {
            body,
            sketch,
            occurrence: occurrence.clone(),
        };
        let sketches = self
            .features
            .iter()
            .filter(|feature| {
                features.contains(&feature.uid)
                    && matches!(
                        feature.def,
                        FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)
                    )
            })
            .map(|sketch| entry(None, Some(sketch.uid)));
        let bodies = bodies.iter().map(|body| entry(Some(*body), None));
        self.display.unselectable.extend(sketches.chain(bodies));
    }
}

impl<K: Kernel> Document<K> {
    /// Lets the view pick a body or a sketch in one occurrence again, or
    /// stops it (`Make Body1 Unselectable`, `Make Body1 Selectable`) unless
    /// nothing changes. Its light bulb, its definition and its geometry stay
    /// as they are. A body that is not there at the marker, a feature that
    /// is no sketch and an occurrence path that is not there are refused.
    pub fn set_selectable(
        &mut self,
        item: Unselectable,
        selectable: bool,
    ) -> Result<(), ModelError> {
        let name = match (item.body, item.sketch) {
            (Some(body), None) => {
                if self.body_shape(body).is_none() {
                    return Err(invalid(format!(
                        "body {body} does not exist at the timeline marker"
                    )));
                }
                self.body_name(body)
            }
            (None, Some(sketch)) => {
                let Some(entry) = self.state.entry(sketch) else {
                    return Err(invalid(format!("{sketch} does not exist")));
                };
                if !matches!(
                    entry.def,
                    FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)
                ) {
                    return Err(invalid(format!("{} is not a sketch", entry.name)));
                }
                entry.name.clone()
            }
            // A whole occurrence (mitcad#3292): named as the Browser names
            // its row, `Bracket:1`.
            (None, None) if !item.occurrence.is_empty() => {
                let uids = path_uids(&item.occurrence).map_err(invalid)?;
                match uids.last() {
                    Some(last) if self.assembly().occurrence(*last).is_some() => {
                        self.assembly().occurrence_name(*last)
                    }
                    _ => {
                        return Err(invalid(format!(
                            "occurrence {} does not exist",
                            item.occurrence
                        )));
                    }
                }
            }
            _ => {
                return Err(invalid(
                    "name either a body or a sketch, or an occurrence alone",
                ));
            }
        };
        if !item.occurrence.is_empty() {
            for uid in path_uids(&item.occurrence).map_err(invalid)? {
                if self.assembly().occurrence(uid).is_none() {
                    return Err(invalid(format!("occurrence {uid} does not exist")));
                }
            }
        }
        // A whole occurrence turned selectable (mitcad#5140): its own entry
        // and every entry inside it go, in this one step.
        let inside: Vec<Unselectable> = if selectable && item.is_occurrence() {
            let uids = path_uids(&item.occurrence).map_err(invalid)?;
            self.state
                .display
                .unselectable
                .iter()
                .filter(|entry| entry.within(&uids))
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let changes = if selectable && item.is_occurrence() {
            !inside.is_empty()
        } else {
            self.state.display.unselectable.contains(&item) == selectable
        };
        if !changes {
            return Ok(());
        }
        // Whole labels, each a message of its own (mitcad#1284).
        let label = if selectable {
            format!("Make {name} Selectable")
        } else {
            format!("Make {name} Unselectable")
        };
        self.apply_with(|state| {
            if selectable {
                for entry in &inside {
                    state.display.unselectable.remove(entry);
                }
                state.display.unselectable.remove(&item);
            } else {
                state.display.unselectable.insert(item);
            }
            Ok((label, (), false))
        })
    }

    /// The bodies and sketches the view does not pick that are there at
    /// the marker (bodies that exist, sketches in the design, occurrence
    /// paths that are placed), in order.
    pub fn unselectable(&self) -> Vec<Unselectable> {
        let entries = &self.state.display.unselectable;
        if entries.is_empty() {
            return Vec::new(); // the usual case, asked on every refresh
        }
        let assembly = self.assembly();
        let placed = |path: &str| {
            path.is_empty()
                || path_uids(path)
                    .is_ok_and(|uids| uids.iter().all(|uid| assembly.occurrence(*uid).is_some()))
        };
        entries
            .iter()
            .filter(|item| {
                placed(&item.occurrence)
                    && match (item.body, item.sketch) {
                        (Some(body), None) => self.body_shape(body).is_some(),
                        (None, Some(sketch)) => self.state.entry(sketch).is_some_and(|entry| {
                            matches!(
                                entry.def,
                                FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)
                            )
                        }),
                        // A whole occurrence (mitcad#3292), placed.
                        (None, None) => item.is_occurrence(),
                        _ => false,
                    }
            })
            .cloned()
            .collect()
    }
}
