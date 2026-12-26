// SPDX-License-Identifier: MIT
//! A reference's link to its sources (mitcad#3200, `reference/sketch-projections.md`,
//! "Reference Faces and Reference Edges"): `detach_reference` keeps the
//! shape a Reference Faces or Reference Edges has now in its definition and
//! stops reading its sources; `link_reference` reads them again. Each is
//! one undo step, `Detach <name>` and `Link <name>`.
//!
//! A link that would fail (a source body, face, edge or occurrence gone) is
//! refused with the reason the feature would give, what to select again,
//! and the reference stays detached: editing it with new picks links it to
//! them.

use std::sync::Arc;

use super::{Document, ModelError, invalid};
use crate::features::reference_geometry::{detached_def, linked_def, reference_detached};
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::notice::FeatureError;

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait ReferenceLinksCommands<K: Kernel> {
    /// Detaches a reference: its definition keeps the surface body or the
    /// curve its last recompute made, and its sources are no longer read.
    /// Refused for another feature, a detached reference and one that has
    /// no result (failed, suppressed or after the marker).
    fn detach_reference(&mut self, uid: FeatureUid) -> Result<(), ModelError>;

    /// Links a detached reference to its sources again; refused, with the
    /// reason, when the reference would not build from them.
    fn link_reference(&mut self, uid: FeatureUid) -> Result<(), ModelError>;
}

impl<K: Kernel> ReferenceLinksCommands<K> for Document<K> {
    fn detach_reference(&mut self, uid: FeatureUid) -> Result<(), ModelError> {
        let entry = self
            .feature(uid)
            .ok_or_else(|| invalid(format!("no feature {uid}")))?
            .clone();
        match reference_detached(&entry.def) {
            None => {
                return Err(invalid(
                    FeatureError::new("only a reference of faces or edges is detached")
                        .with_detail(format!(
                            "{} is no reference_faces or reference_edges",
                            entry.name
                        ))
                        .text(),
                ));
            }
            Some(true) => {
                return Err(invalid(
                    FeatureError::new("the reference is detached already")
                        .with_detail(format!("{} is detached already", entry.name))
                        .text(),
                ));
            }
            Some(false) => {}
        }
        let result = self
            .feature_result(uid)
            .filter(|result| result.status.is_ok() && result.output.is_some())
            .ok_or_else(|| {
                invalid(
                    FeatureError::new(
                        "the reference has no shape to keep: it must build at the timeline marker",
                    )
                    .with_detail(format!("{} has no result at the marker", entry.name))
                    .text(),
                )
            })?;
        let shape = result.shape_set(BodyUid::new(uid, 0));
        let curve = result
            .output
            .as_ref()
            .and_then(|output| output.extras.curve.as_deref())
            .map(Vec::as_slice);
        let def = detached_def(&entry.def, self.kernel(), shape, curve).map_err(invalid)?;
        let label = format!("Detach {}", entry.name);
        self.apply(|state| {
            state.editable(entry.component)?;
            let position = state.require(uid)?;
            let edited = FeatureEntry {
                def,
                ..(*state.features[position]).clone()
            };
            state
                .check_feature(position, &edited)
                .map_err(ModelError::Invalid)?;
            state.features[position] = Arc::new(edited);
            Ok((label, ()))
        })
    }

    fn link_reference(&mut self, uid: FeatureUid) -> Result<(), ModelError> {
        let entry = self
            .feature(uid)
            .ok_or_else(|| invalid(format!("no feature {uid}")))?
            .clone();
        match reference_detached(&entry.def) {
            None => {
                return Err(invalid(
                    FeatureError::new(
                        "only a reference of faces or edges is linked to its sources",
                    )
                    .with_detail(format!(
                        "{} is no reference_faces or reference_edges",
                        entry.name
                    ))
                    .text(),
                ));
            }
            Some(false) => {
                return Err(invalid(
                    FeatureError::new("the reference is linked to its sources already")
                        .with_detail(format!("{} is linked already", entry.name))
                        .text(),
                ));
            }
            Some(true) => {}
        }
        let def: FeatureDef = linked_def(&entry.def).expect("a reference");
        let label = format!("Link {}", entry.name);
        let name = entry.name.clone();
        self.apply_checked(
            |state| {
                state.editable(entry.component)?;
                let position = state.require(uid)?;
                let edited = FeatureEntry {
                    def,
                    ..(*state.features[position]).clone()
                };
                state
                    .check_feature(position, &edited)
                    .map_err(|e| invalid(link_refused(&name, &e)))?;
                state.features[position] = Arc::new(edited);
                Ok((label, ()))
            },
            |_, recomputed| match recomputed
                .result(uid)
                .and_then(|result| result.status.failure())
            {
                Some(error) => Err(invalid(link_refused(&name, &error.text()))),
                None => Ok(()),
            },
        )
    }
}

/// The refusal of a link: the reason the reference would give, its places
/// and detail kept, the reference named for agents.
fn link_refused(name: &str, reason: &str) -> String {
    let reason = FeatureError::from_text(reason);
    FeatureError::new(format!(
        "the reference cannot be linked to its sources: {}",
        reason.message
    ))
    .with_places(reason.places.clone())
    .with_detail(format!("{name}: {}", reason.agent_text()))
    .text()
}
