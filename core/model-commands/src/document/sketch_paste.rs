// SPDX-License-Identifier: MIT
//! Copy and paste of a planar sketch as a sketch of its own (mitcad#2904,
//! GitHub mitcad/Mitcad#798; `reference/sketch-geometry.md`, "Paste a sketch as a new
//! sketch"). The copy is a new sketch feature at the timeline marker, in
//! the source's component, on the source's plane or face with its
//! placement, its geometry, its constraints and its dimensions. The
//! source's own parameters (its dimensions, its placement's values) are
//! copied with their expressions, so that the copy is edited apart from
//! the source; the parameters of the design that they use are shared. Its
//! references to earlier geometry (a face it lies on, linked projections)
//! stay as the source has them and are evaluated at the marker: one that
//! no longer resolves there fails or warns on the copy, as any feature's
//! does, and the command's answer says so. The paste is one undo step.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeSet, HashMap};

use super::copy::copy_def;
use super::{Added, DocState, Document, ModelError, invalid};
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait SketchPasteCommands<K: Kernel> {
    /// Pastes a copy of the planar sketch `sketch` as a new sketch at the
    /// timeline marker, in the source's component; one undo step named
    /// `Paste <copy>`. Returns the copy's uid and name and the parameters
    /// made for it (its dimensions' and its placement's).
    fn paste_sketch(&mut self, sketch: FeatureUid) -> Result<Added, ModelError>;
}

impl<K: Kernel> SketchPasteCommands<K> for Document<K> {
    fn paste_sketch(&mut self, sketch: FeatureUid) -> Result<Added, ModelError> {
        let position = self
            .state
            .position(sketch)
            .ok_or(ModelError::NoSuchFeature(sketch))?;
        let source = self.state.clone();
        let entry = source.entry(sketch).expect("found above");
        match entry.def {
            FeatureDef::Sketch(_) => {}
            FeatureDef::SpatialSketch(_) => {
                return Err(invalid(
                    "a 3D sketch cannot be pasted as a new sketch: only a planar sketch can",
                ));
            }
            _ => {
                return Err(invalid(
                    "only a sketch can be pasted as a new sketch: pick a sketch to copy",
                ));
            }
        }
        // Rolled back: the copy would go before what the sketch is on.
        if position >= source.marker {
            return Err(invalid(
                "the copied sketch is after the timeline marker: move the marker past it \
                 to paste it",
            ));
        }
        self.state.editable(entry.component)?;
        self.apply(|state| {
            let added = state.paste_sketch_copy(&source, entry)?;
            Ok((format!("Paste {}", added.name), added))
        })
    }
}

/// This crate's own part of the methods above.
pub(crate) trait SketchPasteStateOps {
    /// Adds the copy of `entry` (a sketch of `source`, this document's
    /// state before the paste) at the marker.
    fn paste_sketch_copy(
        &mut self,
        source: &DocState,
        entry: &FeatureEntry,
    ) -> Result<Added, ModelError>;
}

impl SketchPasteStateOps for DocState {
    fn paste_sketch_copy(
        &mut self,
        source: &DocState,
        entry: &FeatureEntry,
    ) -> Result<Added, ModelError> {
        let uid = self.new_uid();
        let uids = HashMap::from([(entry.uid, uid)]);
        // Its own parameters copied (new dimension names), the others
        // shared: the same document.
        let params = self.copy_parameters(
            source,
            &[entry],
            &uids,
            &BTreeSet::new(),
            &BTreeSet::new(),
            true,
            &HashMap::new(),
            &[],
        )?;
        let mut def = copy_def(&entry.def, &params.ids, &uids)?;
        params.equation_curves(&mut def);
        let name = self.default_name(def.base_name());
        let copy = FeatureEntry {
            uid,
            name: name.clone(),
            suppressed: entry.suppressed,
            component: entry.component,
            def,
        };
        self.check_values(&copy.def)?;
        self.insert_resolved(copy)
            .map_err(|e| invalid(format!("the copy of the sketch cannot be added: {e}")))?;
        // What goes with the sketch outside its definition: a condition
        // that suppresses it, its light bulb, Show Dimensions.
        if let Some(expression) = source.bindings.suppressed_when.get(&entry.uid) {
            self.bindings
                .suppressed_when
                .insert(uid, params.expression(expression));
        }
        self.copy_light_bulbs(source, &uids);
        if source.display.sketch_dimensions.contains(&entry.uid) {
            self.display.sketch_dimensions.insert(uid);
        }
        let mut parameters = Vec::new();
        for id in self.entry(uid).expect("added").def.params() {
            let made = self.parameters.owner(id) == Some(uid);
            let name = self.parameters.name(id);
            if made && !parameters.contains(&name) {
                parameters.push(name);
            }
        }
        Ok(Added {
            uid,
            name,
            parameters,
        })
    }
}
