// SPDX-License-Identifier: MIT
//! Review and apply a filament refresh without importing its appearance.

use super::super::library_items::library_item;
use super::{
    BTreeMap, Dialect, Document, FileWrite, ItemData, ItemKind, Kernel, Libraries, LibraryKind,
    Material, ModelError, Path, PresetChoice, PrinterChoice, Value, filaments, installed, invalid,
    json, library_folder, material, read_preset, same_name, same_nozzle_option, same_printer,
};
use crate::material::{MaterialVariant, PrinterKey};
#[allow(unused_imports)]
use crate::ops::*;
use crate::print_files::source::PRESET_APPLICABILITY;
use crate::print_keys;

/// One preset's resolved print settings and the destinations they apply to.
pub(crate) struct Update {
    values: filaments::Entry,
    places: Vec<Option<filaments::PrinterNozzle>>,
}

impl Update {
    fn read(
        item: &Material,
        dialect: Dialect,
        path: &Path,
        reader: impl FnOnce(&Path) -> Result<installed::ResolvedPreset, ModelError>,
    ) -> Result<Self, ModelError> {
        let imported = read_preset(dialect, path, reader)?;
        let [(source, _)] = imported.materials.as_slice() else {
            return Err(invalid("a print settings update needs one filament preset"));
        };
        let separate = same_name(&item.name, &source.name);
        if !separate && !same_name(&item.name, &material::split_filament_name(&source.name).0) {
            return Err(invalid("the filament does not match the selected material"));
        }
        let mut values = filaments::Entry::of_preset(source);
        // Identity, compatibility and colour are outside the refresh. Read
        // compatibility first, since it is how a slicer names the variants.
        values.filament.remove("filament_settings_id");
        values.filament.remove("filament_colour");
        for keys in values.slicer.values_mut() {
            keys.retain(|key, _| {
                !PRESET_APPLICABILITY.contains(&key.as_str())
                    && !matches!(key.as_str(), "default_filament_colour" | "filament_colour")
            });
        }
        let places = if values.printers.is_empty()
            || (values.printers.len() == 1 && separate && item.variants.is_empty())
        {
            vec![None]
        } else {
            values.printers.iter().cloned().map(Some).collect()
        };
        Ok(Self { values, places })
    }

    fn selected(
        &self,
        printers: Option<&[PrinterChoice]>,
        place: Option<&filaments::PrinterNozzle>,
    ) -> bool {
        printers.is_none_or(|chosen| {
            let matches = |(printer, nozzle): &filaments::PrinterNozzle| {
                chosen.iter().any(|choice| choice.takes(printer, *nozzle))
            };
            place.map_or_else(
                || self.values.printers.is_empty() || self.values.printers.iter().any(matches),
                matches,
            )
        })
    }

    /// Modify just the reviewed setting values, recording what the user sees
    /// before applying. A variant inherits the base, so compare effective
    /// values and write only the keys that need an override.
    fn apply(
        &self,
        original: &Material,
        material: &mut Material,
        place: Option<&filaments::PrinterNozzle>,
    ) -> Vec<Value> {
        let index = place.and_then(|(p, n)| original.variants.iter().position(|v| v.is_for(p, *n)));
        let effective = index.or_else(|| {
            place.and_then(|(printer, nozzle)| {
                original
                    .variant_for(&PrinterKey::new(printer, *nozzle))
                    .map(|(i, _)| i)
            })
        });
        let (current_filament, current_slicer) = original.values_with(effective);
        let mut filament = BTreeMap::new();
        let mut slicer = material::SlicerKeys::new();
        let mut changes = Vec::new();
        for (key, incoming) in &self.values.filament {
            let local = current_filament.get(key);
            if local == Some(incoming) {
                continue;
            }
            // A missing value cannot be represented in a variant: leave a
            // new base key alone if adding it would change another variant.
            let kept = place.is_none()
                && local.is_none()
                && original
                    .variants
                    .iter()
                    .any(|v| !v.filament.contains_key(key));
            if !kept {
                filament.insert(key.clone(), incoming.clone());
            }
            let name = print_keys::key(key).map_or(key.as_str(), |def| def.name);
            changes
                .push(json!({"setting": name, "local": local, "incoming": incoming, "kept": kept}));
        }
        for (dialect, keys) in &self.values.slicer {
            for (key, incoming) in keys {
                let local = current_slicer.get(dialect).and_then(|own| own.get(key));
                if local == Some(incoming) {
                    continue;
                }
                let kept = place.is_none()
                    && local.is_none()
                    && original.variants.iter().any(|v| {
                        !v.slicer
                            .get(dialect)
                            .is_some_and(|own| own.contains_key(key))
                    });
                if !kept {
                    slicer
                        .entry(dialect.clone())
                        .or_default()
                        .insert(key.clone(), incoming.clone());
                }
                changes.push(
                    json!({"setting": key, "local": local, "incoming": incoming, "kept": kept}),
                );
            }
        }
        if changes.is_empty() {
            return changes;
        }
        if let Some((printer, nozzle)) = place {
            let variant = match index {
                Some(index) => &mut material.variants[index],
                None => {
                    let mut variant = MaterialVariant::new(printer, *nozzle);
                    if let Some(previous) = effective {
                        variant
                            .filament
                            .clone_from(&original.variants[previous].filament);
                        variant
                            .slicer
                            .clone_from(&original.variants[previous].slicer);
                    }
                    material.variants.push(variant);
                    material.variants.last_mut().expect("added variant")
                }
            };
            variant.filament.extend(filament);
            for (dialect, keys) in slicer {
                variant.slicer.entry(dialect).or_default().extend(keys);
            }
        } else {
            // Freeze inherited values before changing the base, so that
            // this update leaves every printer and nozzle variant alone.
            for variant in &mut material.variants {
                for key in filament.keys() {
                    if let Some(old) = material.filament.get(key) {
                        variant
                            .filament
                            .entry(key.clone())
                            .or_insert_with(|| old.clone());
                    }
                }
                for (dialect, keys) in &slicer {
                    if let Some(old) = material.slicer.get(dialect) {
                        for key in keys.keys() {
                            if let Some(value) = old.get(key) {
                                variant
                                    .slicer
                                    .entry(dialect.clone())
                                    .or_default()
                                    .entry(key.clone())
                                    .or_insert_with(|| value.clone());
                            }
                        }
                    }
                }
            }
            material.filament.extend(filament);
            for (dialect, keys) in slicer {
                material.slicer.entry(dialect).or_default().extend(keys);
            }
        }
        changes
    }

    fn review(&self, target: &Target) -> Value {
        let variants: Vec<Value> = self.places.iter().map(|place| {
            let mut locations = vec![json!({"changes": self.apply(&target.original, &mut target.original.clone(), place.as_ref())})];
            for (_, copy) in &target.copies {
                locations.push(json!({"design": copy.name, "changes": self.apply(copy, &mut copy.clone(), place.as_ref())}));
            }
            let printer = place.as_ref().map(|(p, _)| p);
            let nozzle = place.as_ref().and_then(|(_, n)| *n);
            json!({"printer": printer, "nozzle": nozzle, "locations": locations})
        }).collect();
        let printers: Vec<_> = self
            .values
            .printers
            .iter()
            .map(|(printer, nozzle)| json!({"printer": printer, "nozzle": nozzle}))
            .collect();
        json!({"id": target.original.id, "name": target.original.name, "variants": variants, "printers": printers})
    }
}

// Qt writes a whole JSON number without a decimal point. The review must
// compare the setting value even when its number has a different spelling.
fn same_review(approved: &Value, current: &Value) -> bool {
    match (approved, current) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_review(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len()
                && a.iter()
                    .all(|(key, value)| b.get(key).is_some_and(|other| same_review(value, other)))
        }
        _ => approved == current,
    }
}

/// The exact library material and active design copies to which a review
/// applies. Appearance definitions come back unchanged from the library file.
#[derive(Clone)]
pub(crate) struct Target {
    original: Material,
    copies: Vec<(usize, Material)>,
}

/// This crate's own part of the methods above.
pub(crate) trait SlicerPresetsUpdateOps<K: Kernel> {
    fn preset_update_target(&self, libraries: &Libraries, id: &str) -> Result<Target, ModelError>;

    fn review_preset_update(
        &self,
        libraries: &Libraries,
        id: &str,
        dialect: Dialect,
        path: &Path,
        reader: impl FnOnce(&Path) -> Result<installed::ResolvedPreset, ModelError>,
    ) -> Result<Value, ModelError>;

    fn update_preset_settings(
        &mut self,
        project: Option<&Path>,
        dialect: Dialect,
        choices: &[PresetChoice],
        printers: Option<&[PrinterChoice]>,
        reader: &mut impl FnMut(&Path) -> Result<installed::ResolvedPreset, ModelError>,
    ) -> Result<Vec<Value>, ModelError>;
}

impl<K: Kernel> SlicerPresetsUpdateOps<K> for Document<K> {
    fn preset_update_target(&self, libraries: &Libraries, id: &str) -> Result<Target, ModelError> {
        let item = library_item(libraries, LibraryKind::User, ItemKind::Material, id)?;
        let ItemData::Material { material, .. } = &item.data else {
            unreachable!("a material's folder")
        };
        let copies = self
            .state
            .materials
            .iter()
            .enumerate()
            .filter(|(_, copy)| {
                copy.origin.as_ref().is_some_and(|origin| {
                    origin.library == LibraryKind::User.id() && origin.id == id
                })
            })
            .map(|(index, copy)| (index, copy.clone()))
            .collect();
        Ok(Target {
            original: material.clone(),
            copies,
        })
    }

    fn review_preset_update(
        &self,
        libraries: &Libraries,
        id: &str,
        dialect: Dialect,
        path: &Path,
        reader: impl FnOnce(&Path) -> Result<installed::ResolvedPreset, ModelError>,
    ) -> Result<Value, ModelError> {
        let target = self.preset_update_target(libraries, id)?;
        Ok(Update::read(&target.original, dialect, path, reader)?.review(&target))
    }

    fn update_preset_settings(
        &mut self,
        project: Option<&Path>,
        dialect: Dialect,
        choices: &[PresetChoice],
        printers: Option<&[PrinterChoice]>,
        reader: &mut impl FnMut(&Path) -> Result<installed::ResolvedPreset, ModelError>,
    ) -> Result<Vec<Value>, ModelError> {
        let library = LibraryKind::User;
        let libraries = self.print_libraries(project);
        let folder = library_folder(&libraries, library)?;
        let mut changed: BTreeMap<String, Target> = BTreeMap::new();
        let mut selected: BTreeMap<String, Vec<Option<filaments::PrinterNozzle>>> = BTreeMap::new();
        for choice in choices {
            let review = choice
                .review
                .as_ref()
                .ok_or_else(|| invalid("review the filament's print settings before updating"))?;
            let id = review["id"]
                .as_str()
                .ok_or_else(|| invalid("select a material to update in My library"))?;
            let target = self.preset_update_target(&libraries, id)?;
            let update = Update::read(&target.original, dialect, &choice.path, &mut *reader)?;
            let current = update.review(&target);
            let selected_reviews = |review: &Value| {
                review["variants"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|variant| {
                        let place = variant["printer"]
                            .as_str()
                            .map(|p| (p.to_owned(), variant["nozzle"].as_f64()));
                        update.selected(printers, place.as_ref())
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            };
            let current = selected_reviews(&current);
            let approved = selected_reviews(review);
            let differs = current.iter().any(|variant| {
                variant["locations"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .any(|location| {
                        location["changes"]
                            .as_array()
                            .is_some_and(|changes| !changes.is_empty())
                    })
            });
            if differs && !same_review(&json!(approved), &json!(current)) {
                return Err(invalid(
                    "the print settings changed since the review; reopen Import Presets to review them again",
                ));
            }
            let revised = changed
                .entry(id.to_owned())
                .or_insert_with(|| target.clone());
            let used = selected.entry(id.to_owned()).or_default();
            for place in &update.places {
                if !update.selected(printers, place.as_ref()) {
                    continue;
                }
                if used.iter().any(|previous| match (place, previous) {
                    (Some((a, x)), Some((b, y))) => {
                        same_printer(a, b) && same_nozzle_option(*x, *y)
                    }
                    // A change to this material's defaults and its individual
                    // variants needs two reviews of the inherited values.
                    _ => true,
                }) {
                    return Err(invalid(
                        "select one preset per material, printer and nozzle",
                    ));
                }
                used.push(place.clone());
                update.apply(&target.original, &mut revised.original, place.as_ref());
                for ((_, original), (_, copy)) in target.copies.iter().zip(&mut revised.copies) {
                    update.apply(original, copy, place.as_ref());
                }
            }
        }
        let mut files = Vec::new();
        let mut copies = Vec::new();
        let mut items = Vec::new();
        for (id, mut revised) in changed {
            let item = library_item(&libraries, library, ItemKind::Material, &id)?;
            let ItemData::Material {
                material,
                appearances,
            } = &item.data
            else {
                unreachable!("a material's folder")
            };
            let old = item.data.version();
            let mut version = old;
            let path = folder.join(&item.path);
            let library_changed = revised.original != *material;
            if library_changed {
                version = old + 1;
                revised.original.version = Some(version);
                revised.original.check().map_err(invalid)?;
                let data = ItemData::Material {
                    material: revised.original,
                    appearances: appearances.clone(),
                };
                files.push(FileWrite::reviewed_item(
                    path.clone(),
                    &item.path,
                    &item.data,
                    &data,
                )?);
            }
            let start = copies.len();
            for (index, mut copy) in revised.copies {
                if library_changed && let Some(origin) = &mut copy.origin {
                    if origin.version == Some(old) {
                        copy.version = Some(version);
                        origin.version = Some(version);
                    }
                    if origin.declined == Some(old) {
                        origin.declined = Some(version);
                    }
                }
                if copy != self.state.materials[index] {
                    self.check_material(&copy, Some(index))?;
                    copies.push((index, copy));
                }
            }
            if library_changed || copies.len() > start {
                items.push(json!({"kind": "material", "id": id, "name": material.name, "version": version, "path": path.to_string_lossy()}));
            }
        }
        if !items.is_empty() {
            self.with_files(
                "Update Filament Print Settings".to_owned(),
                files,
                move |state| {
                    for (index, copy) in copies {
                        state.materials[index] = copy;
                    }
                    Ok(())
                },
            )?;
        }
        Ok(items)
    }
}
