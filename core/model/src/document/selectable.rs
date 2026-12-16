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

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::display::path_uids;
use super::{Document, ModelError, invalid};
use crate::features::FeatureDef;
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;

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
