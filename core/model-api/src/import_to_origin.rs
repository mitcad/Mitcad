// SPDX-License-Identifier: MIT
//! Move to origin of an import (mitcad#5435): `import_file`'s `to_origin`
//! moves what the file brought by one translation, so that the box around
//! all of it has its middle at the origin in X and Y and its lowest point
//! at Z = 0, in the coordinates of the component it was imported into.
//! The bodies the import put there move by a Move (`move`, Translate along
//! the model axes), the occurrences it placed there by a Move of
//! occurrences (`move_occurrence`), both in that component's timeline, so
//! that several parts of one file keep their places relative to each
//! other. The caller makes them one undo step with the import.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::ApiError;
use super::physical_extent::placed_box;
use mitcad_model::exchange::{ImportWrapper, ImportedFile};
use mitcad_model::features::{FeatureDef, MoveDef, MoveOccurrenceDef, MoveSpec};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, ValueInput};

/// A motion below this (mm) along every axis is none: no feature is added.
const STILL: f64 = 1e-9;

/// What an import put into the component it imported into: its own bodies
/// there and the occurrences it placed there (a wrapped import's one
/// occurrence, a 3MF file's repeated parts, an assembly's top instances).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ImportedHere {
    pub component: ComponentUid,
    pub bodies: Vec<BodyUid>,
    pub occurrences: Vec<OccurrenceUid>,
}

impl ImportedHere {
    /// Of an import's result; `active` is the component imported into when
    /// nothing tells it (an import that brought nothing).
    pub fn of<K: Kernel>(
        doc: &Document<K>,
        imported: &ImportedFile,
        wrapper: Option<&ImportWrapper>,
        active: ComponentUid,
    ) -> Self {
        let assembly = doc.assembly();
        let (bodies, occurrences): (Vec<BodyUid>, Vec<OccurrenceUid>) = match (wrapper, imported) {
            // Wrapped: everything is in the new component, placed once.
            (Some(wrapper), _) => (Vec::new(), vec![wrapper.occurrence]),
            (None, ImportedFile::Base(base)) => {
                (base.bodies.iter().map(|b| b.uid).collect(), Vec::new())
            }
            (
                None,
                ImportedFile::Components {
                    components, loose, ..
                },
            ) => {
                // The occurrences placed in a component the import did not
                // make: those in the component imported into.
                let made: BTreeSet<ComponentUid> = components.iter().map(|c| c.component).collect();
                let top = components
                    .iter()
                    .flat_map(|c| c.occurrences.iter().copied())
                    .filter(|o| {
                        assembly
                            .occurrence(*o)
                            .is_some_and(|o| !made.contains(&o.parent))
                    })
                    .collect();
                let loose = loose
                    .iter()
                    .flat_map(|l| l.bodies.iter().map(|b| b.uid))
                    .collect();
                (loose, top)
            }
        };
        let component = bodies
            .iter()
            .find_map(|b| doc.body_component(*b))
            .or_else(|| {
                occurrences
                    .iter()
                    .find_map(|o| assembly.occurrence(*o).map(|o| o.parent))
            })
            .unwrap_or(active);
        Self {
            component,
            bodies,
            occurrences,
        }
    }

    /// The box around it all in the coordinates of the component it is
    /// in; None when nothing of it has an extent.
    pub fn bounding_box<K: Kernel>(
        &self,
        doc: &Document<K>,
    ) -> Result<Option<BoundingBox>, ApiError> {
        let mut found = None;
        for body in &self.bodies {
            if let Some(shape) = doc.body_shape(*body) {
                let placed = placed_box(doc.kernel(), shape, &Transform::IDENTITY)
                    .map_err(|e| ApiError(e.to_string()))?;
                found = joined(found, placed);
            }
        }
        for occurrence in &self.occurrences {
            let Some(placed) = doc.assembly().occurrence(*occurrence) else {
                continue;
            };
            let Some(step) = doc.placement(*occurrence) else {
                continue;
            };
            found = joined(found, component_box(doc, placed.component, &step)?);
        }
        Ok(found)
    }
}

/// The box around both.
fn joined(a: Option<BoundingBox>, b: Option<BoundingBox>) -> Option<BoundingBox> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a.union(&b)),
        (a, b) => a.or(b),
    }
}

/// The box of a component's bodies and of its occurrences' components,
/// placed by `t` (from the component's coordinates into those the box is
/// wanted in).
fn component_box<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    t: &Transform,
) -> Result<Option<BoundingBox>, ApiError> {
    let mut found = None;
    for body in doc.component_bodies(component) {
        if let Some(shape) = doc.body_shape(body) {
            let placed = placed_box(doc.kernel(), shape, t).map_err(|e| ApiError(e.to_string()))?;
            found = joined(found, placed);
        }
    }
    let children: Vec<(OccurrenceUid, ComponentUid)> = doc
        .assembly()
        .children(component)
        .map(|o| (o.uid, o.component))
        .collect();
    for (occurrence, child) in children {
        let Some(step) = doc.placement(occurrence) else {
            continue;
        };
        found = joined(found, component_box(doc, child, &t.after(&step))?);
    }
    Ok(found)
}

/// The translation that takes a box's middle in X and Y to the origin and
/// its lowest point to Z = 0.
pub(super) fn offset_to_origin(b: &BoundingBox) -> [f64; 3] {
    // + 0.0 turns -0.0 into 0.0.
    [
        -(b.min[0] + b.max[0]) / 2.0 + 0.0,
        -(b.min[1] + b.max[1]) / 2.0 + 0.0,
        -b.min[2] + 0.0,
    ]
}

/// Moves what an import put into its component to the origin: a Move of
/// its bodies and a Move of its occurrences, each an undo step of its own
/// (the caller merges them with the import's). The reply: the `offset`
/// (mm) and the `features` added (`uid`, `name`); none when it is at the
/// origin already. Refused in words when nothing of it has an extent or a
/// move fails; the caller then takes the import back.
pub(super) fn move_to_origin<K: Kernel>(
    doc: &mut Document<K>,
    here: &ImportedHere,
) -> Result<Value, ApiError> {
    let bbox = here.bounding_box(doc)?.ok_or_else(|| {
        ApiError("the imported file has nothing with an extent to move to the origin".to_owned())
    })?;
    let offset = offset_to_origin(&bbox);
    let mut features = Vec::new();
    if offset.iter().all(|v| v.abs() < STILL) {
        return Ok(json!({"offset": [0.0, 0.0, 0.0], "features": features}));
    }
    let translation = || MoveSpec::TranslateXyz {
        x: ValueInput::Number(offset[0]),
        y: ValueInput::Number(offset[1]),
        z: ValueInput::Number(offset[2]),
    };
    let mut defs: Vec<FeatureDef<ValueInput>> = Vec::new();
    if !here.bodies.is_empty() {
        defs.push(FeatureDef::Move(MoveDef {
            bodies: here.bodies.clone(),
            transform: translation(),
            copy: false,
            curves: Vec::new(),
            context: None,
        }));
    }
    if !here.occurrences.is_empty() {
        defs.push(FeatureDef::MoveOccurrence(MoveOccurrenceDef::new(
            here.occurrences.clone(),
            translation(),
        )));
    }
    for def in &defs {
        let added = doc.add_feature_to(def, None, Some(here.component))?;
        if let Some(FeatureStatus::Failed(error)) = doc.status(added.uid) {
            return Err(ApiError(format!(
                "the imported file could not be moved to the origin: {}",
                error.message
            )));
        }
        features.push(json!({"uid": added.uid, "name": added.name}));
    }
    Ok(json!({"offset": offset, "features": features}))
}
