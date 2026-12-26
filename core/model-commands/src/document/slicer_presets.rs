// SPDX-License-Identifier: MIT
//! The user presets of an installed Bambu-family slicer, and the slicer's
//! own presets the user enabled there (mitcad#871), listed and imported
//! (mitcad#830; [`crate::print_files::installed`] finds and reads them):
//! each preset with the item of the same kind and name its target
//! has (the design's own, or a library's), and the import of the ticked
//! ones in one go, each with the values it inherits from the slicer's
//! system presets. A ticked preset whose name the target has either
//! overrides that item (its next version in a library; the design's item
//! in the design) or comes in as a copy under the next free name
//! (`<name> 2`). Into the design it is one undo step.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::library_items::{FileWrite, free_name, library_folder};
use super::print_import::IMPORT_ORIGIN;
use super::{Document, ModelError, invalid};
use crate::appearance::Appearance;
use crate::kernel::Kernel;
use crate::material::{self, Material, MaterialChange, MaterialOrigin, same_nozzle, same_printer};
use crate::print_files::filaments::{self, PrinterChoice};
use crate::print_files::installed::{self, SlicerFolder};
use crate::print_files::{self, ImportReport};
use crate::print_keys::{Dialect, PrintSet};
use crate::print_library::{ItemData, ItemKind, Libraries, LibraryKind};
use crate::print_profile::{ProfileChange, free_id, slug};
use crate::properties::same_name;

pub(crate) mod update;

/// What a ticked preset does when its target has an item of its kind and
/// name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SameName {
    /// It comes in as a new item under the next free name: nothing is lost.
    #[default]
    Copy,
    /// The existing item takes its values.
    Override,
    /// Apply only the reviewed print settings to a material in My library.
    UpdatePrintSettings,
}

/// A preset ticked for the import.
#[derive(Debug, Clone, PartialEq)]
pub struct PresetChoice {
    pub path: PathBuf,
    pub same: SameName,
    pub review: Option<Value>,
}

/// The item a target has of a kind and name: its id, name and place
/// (`design`, `user`, `project`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Existing {
    id: String,
    name: String,
    place: &'static str,
}

fn item_kind(set: PrintSet) -> ItemKind {
    match set {
        PrintSet::Printer => ItemKind::Printer,
        PrintSet::Process => ItemKind::Process,
        PrintSet::Filament => ItemKind::Material,
    }
}

fn rename(item: &mut ItemData, name: String) {
    match item {
        ItemData::Material { material, .. } => material.name = name,
        ItemData::Profile(profile) => profile.name = name,
    }
}

fn set_id(item: &mut ItemData, id: String) {
    match item {
        ItemData::Material { material, .. } => material.id = id,
        ItemData::Profile(profile) => profile.id = id,
    }
}

/// A profile's or material's slicer text as a change's values.
fn slicer_change(
    slicer: &BTreeMap<String, BTreeMap<String, String>>,
) -> BTreeMap<String, BTreeMap<String, Value>> {
    slicer
        .iter()
        .map(|(dialect, keys)| {
            let keys = keys
                .iter()
                .map(|(key, text)| (key.clone(), json!(text)))
                .collect();
            (dialect.clone(), keys)
        })
        .collect()
}

/// Whether two nozzles (none: any) are the same.
fn same_nozzle_option(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(x), Some(y)) => same_nozzle(x, y),
        (None, None) => true,
        _ => false,
    }
}

/// An item read from a preset, with the preset's file name.
pub(crate) struct PresetItem {
    item: ItemData,
    file: String,
    same: SameName,
}

/// What an import does: the items that override existing ones, those
/// that come in (copies renamed already), and what its answer says.
pub(crate) struct Plan {
    label: String,
    dialect: Dialect,
    overrides: Vec<(Existing, PresetItem)>,
    added: Vec<PresetItem>,
    copied: Vec<Value>,
    report: Value,
}

fn read_preset(
    dialect: Dialect,
    path: &Path,
    reader: impl FnOnce(&Path) -> Result<installed::ResolvedPreset, ModelError>,
) -> Result<print_files::Imported, ModelError> {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    // A panic of the installed-file reader is an import error (mitcad#922).
    crate::reader_guard::catch_panic(
        &path.to_string_lossy(),
        || {
            let mut resolved = reader(path)?;
            let text = Value::Object(std::mem::take(&mut resolved.map)).to_string();
            let mut imported = print_files::read_file(&file, text.as_bytes(), Some(dialect))
                .map_err(|e| invalid(format!("{file}: {e}")))?;
            imported.resolved_from(&resolved);
            Ok(imported)
        },
        ModelError::Invalid,
    )
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait SlicerPresetsCommands<K: Kernel> {
    /// The `slicer_presets` query: the user presets of each slicer data
    /// folder in `folders`, then the system presets the user enabled there
    /// (`system`, with their `vendor`), each with the item of its kind and
    /// name the target has (`same`: `into` None is the design). A
    /// filament's preset names its filament and the printers and nozzles
    /// it is for (mitcad#1054: `filament`, `printers` `[{printer,
    /// nozzle}]`), its filament's name the target has as `same`; each
    /// slicer lists the printers and nozzles its presets are for
    /// (`printers`); `merge` the target's separate materials of one
    /// filament ([`Document::separate_filaments_json`]).
    fn slicer_presets_json(
        &self,
        folders: &[SlicerFolder],
        into: Option<LibraryKind>,
        project: Option<&Path>,
        review_updates: bool,
    ) -> Value;

    /// Imports the presets `presets` (user or system ones) of the slicer
    /// `dialect` whose data folder is `folder` (whose system presets fill
    /// in what they inherit) into the design (`into` None: one undo step) or the user's
    /// or the project's library. A preset whose name the target has
    /// follows its choice ([`SameName`]); two of one name in one import
    /// make the second a copy. The answer lists what came in and what was
    /// overridden, as `import_print_profile`'s, with `overridden` and
    /// `copied`.
    ///
    /// The filament presets of one filament come in as one material with
    /// a variant per printer and nozzle (mitcad#1054,
    /// [`filaments::merge_filaments`]); with `printers` only the presets
    /// and variants of those printers and nozzles. With `merge_separate`
    /// the target's separate materials of one filament are merged first,
    /// in the same undo step (`merged` in the answer); then `presets` may
    /// be empty.
    #[allow(clippy::too_many_arguments)]
    fn import_slicer_presets(
        &mut self,
        dialect: Dialect,
        folder: &Path,
        presets: &[PresetChoice],
        into: Option<LibraryKind>,
        project: Option<&Path>,
        printers: Option<&[PrinterChoice]>,
        merge_separate: bool,
    ) -> Result<Value, ModelError>;

    /// Imports presets through a caller-supplied reader, including inheritance.
    /// A design target never opens a print library.
    #[allow(clippy::too_many_arguments)]
    fn import_slicer_presets_with_reader(
        &mut self,
        dialect: Dialect,
        presets: &[PresetChoice],
        into: Option<LibraryKind>,
        project: Option<&Path>,
        printers: Option<&[PrinterChoice]>,
        merge_separate: bool,
        reader: impl FnMut(&Path) -> Result<installed::ResolvedPreset, ModelError>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> SlicerPresetsCommands<K> for Document<K> {
    fn slicer_presets_json(
        &self,
        folders: &[SlicerFolder],
        into: Option<LibraryKind>,
        project: Option<&Path>,
        review_updates: bool,
    ) -> Value {
        let libraries = self.print_libraries(project);
        let slicers: Vec<Value> = folders
            .iter()
            .map(|slicer| {
                let mut reader = installed::PresetReader::new(&slicer.folder);
                // The user's, then the slicer's own the user enabled
                // (mitcad#871).
                let found: Vec<installed::FoundPreset> = installed::user_presets(&slicer.folder)
                    .into_iter()
                    .chain(installed::system_presets(&slicer.folder, slicer.dialect))
                    .collect();
                // A filament's printers: its own compatible printers, else
                // those of the enabled preset it inherits from, else its
                // name's (mitcad#1054).
                let printers_of = |preset: &installed::FoundPreset| {
                    let mut compatible = preset.compatible.clone();
                    if compatible.is_empty()
                        && let Some(base) = &preset.inherits
                        && let Some(found_base) = found
                            .iter()
                            .find(|p| p.set == PrintSet::Filament && &p.name == base)
                    {
                        compatible = found_base.compatible.clone();
                    }
                    filaments::preset_printers(&preset.name, &compatible)
                };
                // The filaments of two presets or more: a material each.
                let filament_of =
                    |preset: &installed::FoundPreset| material::split_filament_name(&preset.name).0;
                let mut presets_of: BTreeMap<String, usize> = BTreeMap::new();
                for preset in found.iter().filter(|p| p.set == PrintSet::Filament) {
                    *presets_of
                        .entry(filament_of(preset).to_lowercase())
                        .or_default() += 1;
                }
                let mut all_printers: Vec<filaments::PrinterNozzle> = Vec::new();
                let presets: Vec<Value> = found
                    .iter()
                    .map(|preset| {
                        let kind = item_kind(preset.set);
                        let mut entry = json!({
                            "kind": kind.id(),
                            "name": preset.name,
                            "path": preset.path.to_string_lossy(),
                            "account": (preset.vendor.is_none()).then_some(&preset.account),
                            "inherits": preset.inherits,
                            "system": preset.vendor.is_some(),
                            "vendor": preset.vendor,
                        });
                        let mut same_as = preset.name.clone();
                        if preset.set == PrintSet::Filament {
                            let filament = filament_of(preset);
                            let siblings = presets_of
                                .get(&filament.to_lowercase())
                                .copied()
                                .unwrap_or(0);
                            let printers = printers_of(preset);
                            for place in &printers {
                                if !all_printers.iter().any(|p| {
                                    same_printer(&p.0, &place.0) && same_nozzle_option(p.1, place.1)
                                }) {
                                    all_printers.push(place.clone());
                                }
                            }
                            // A filament of several presets comes in as one
                            // material of its name.
                            if siblings > 1 {
                                same_as = filament.clone();
                            }
                            entry["filament"] = json!(filament);
                            entry["printers"] = json!(
                                printers
                                    .iter()
                                    .map(|(p, n)| json!({"printer": p, "nozzle": n}))
                                    .collect::<Vec<_>>()
                            );
                            if review_updates && into == Some(LibraryKind::User) {
                                let target = self
                                    .same_named(&libraries, into, kind, &preset.name)
                                    .or_else(|| self.same_named(&libraries, into, kind, &filament));
                                if let Some(target) = target
                                    && let Ok(review) = self.review_preset_update(
                                        &libraries,
                                        &target.id,
                                        slicer.dialect,
                                        &preset.path,
                                        |path| reader.resolve(path).map_err(invalid),
                                    )
                                {
                                    entry["update"] = review;
                                }
                            }
                        }
                        entry["same"] = self
                            .same_named(&libraries, into, kind, &same_as)
                            .map(|e| json!({"id": e.id, "name": e.name, "place": e.place}))
                            .unwrap_or(Value::Null);
                        entry
                    })
                    .collect();
                json!({
                    "dialect": slicer.dialect.id(),
                    "name": slicer.dialect.name(),
                    "folder": slicer.folder.to_string_lossy(),
                    "flatpak": slicer.flatpak,
                    "presets": presets,
                    "printers": all_printers
                        .iter()
                        .map(|(p, n)| json!({"printer": p, "nozzle": n}))
                        .collect::<Vec<_>>(),
                })
            })
            .collect();
        json!({
            "slicers": slicers,
            "merge": self.separate_filaments_json(&libraries, into),
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn import_slicer_presets(
        &mut self,
        dialect: Dialect,
        folder: &Path,
        presets: &[PresetChoice],
        into: Option<LibraryKind>,
        project: Option<&Path>,
        printers: Option<&[PrinterChoice]>,
        merge_separate: bool,
    ) -> Result<Value, ModelError> {
        let mut reader = installed::PresetReader::new(folder);
        self.import_slicer_presets_with_reader(
            dialect,
            presets,
            into,
            project,
            printers,
            merge_separate,
            |path| reader.resolve(path).map_err(invalid),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn import_slicer_presets_with_reader(
        &mut self,
        dialect: Dialect,
        presets: &[PresetChoice],
        into: Option<LibraryKind>,
        project: Option<&Path>,
        printers: Option<&[PrinterChoice]>,
        merge_separate: bool,
        mut reader: impl FnMut(&Path) -> Result<installed::ResolvedPreset, ModelError>,
    ) -> Result<Value, ModelError> {
        if !dialect.bambu_family() {
            return Err(invalid(format!(
                "{} keeps no presets MitCad reads from its folder",
                dialect.name()
            )));
        }
        if presets.is_empty() && !merge_separate {
            return Err(invalid("no presets to import"));
        }
        let (updates, regular): (Vec<_>, Vec<_>) = presets
            .iter()
            .cloned()
            .partition(|preset| preset.same == SameName::UpdatePrintSettings);
        if !updates.is_empty() {
            if into != Some(LibraryKind::User) || merge_separate {
                return Err(invalid(
                    "print settings can only be updated in My library without merging separate materials",
                ));
            }
            return self.as_one_step(|doc| {
                let mut answer = if regular.is_empty() {
                    json!({"dialect": dialect.id(), "into": "user", "items": [], "copied": [], "overridden": []})
                } else {
                    doc.import_presets_now(dialect, &regular, into, project, printers, &mut reader)?
                };
                let updated = doc.update_preset_settings(project, dialect, &updates, printers, &mut reader)?;
                answer["items"].as_array_mut().expect("library import items").extend(updated.iter().cloned());
                answer["updated"] = json!(updated);
                Ok(answer)
            });
        }
        if !merge_separate {
            return self.import_presets_now(dialect, presets, into, project, printers, &mut reader);
        }
        self.as_one_step(|doc| {
            let merged = doc.merge_separate_filaments(into, project)?;
            let mut answer = if presets.is_empty() {
                json!({"dialect": dialect.id(), "into": into.map_or("design", |l| l.id())})
            } else {
                doc.import_presets_now(dialect, presets, into, project, printers, &mut reader)?
            };
            answer["merged"] = merged;
            Ok(answer)
        })
    }
}

/// This crate's own part of the methods above.
pub(crate) trait SlicerPresetsOps<K: Kernel> {
    /// The item of `kind` and `name` the target has: the design's own
    /// (`into` None) or the library's.
    fn same_named(
        &self,
        libraries: &Libraries,
        into: Option<LibraryKind>,
        kind: ItemKind,
        name: &str,
    ) -> Option<Existing>;

    /// [`Document::import_slicer_presets`] of the presets themselves.
    fn import_presets_now(
        &mut self,
        dialect: Dialect,
        presets: &[PresetChoice],
        into: Option<LibraryKind>,
        project: Option<&Path>,
        printers: Option<&[PrinterChoice]>,
        reader: &mut impl FnMut(&Path) -> Result<installed::ResolvedPreset, ModelError>,
    ) -> Result<Value, ModelError>;

    fn import_presets_into_design(&mut self, plan: Plan) -> Result<Value, ModelError>;

    fn import_presets_into_library(
        &mut self,
        plan: Plan,
        libraries: &Libraries,
        library: LibraryKind,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> SlicerPresetsOps<K> for Document<K> {
    fn same_named(
        &self,
        libraries: &Libraries,
        into: Option<LibraryKind>,
        kind: ItemKind,
        name: &str,
    ) -> Option<Existing> {
        match into {
            None => match kind {
                ItemKind::Material => self
                    .state
                    .materials
                    .iter()
                    .find(|m| same_name(&m.name, name))
                    .map(|m| Existing {
                        id: m.id.clone(),
                        name: m.name.clone(),
                        place: "design",
                    }),
                _ => self
                    .state
                    .print_profiles
                    .iter()
                    .find(|p| ItemKind::of_profile(p.kind) == kind && same_name(&p.name, name))
                    .map(|p| Existing {
                        id: p.id.clone(),
                        name: p.name.clone(),
                        place: "design",
                    }),
            },
            Some(library) => libraries
                .items
                .iter()
                .find(|i| {
                    i.library == library && i.data.kind() == kind && same_name(i.data.name(), name)
                })
                .map(|i| Existing {
                    id: i.data.id().to_owned(),
                    name: i.data.name().to_owned(),
                    place: library.id(),
                }),
        }
    }

    fn import_presets_now(
        &mut self,
        dialect: Dialect,
        presets: &[PresetChoice],
        into: Option<LibraryKind>,
        project: Option<&Path>,
        printers: Option<&[PrinterChoice]>,
        reader: &mut impl FnMut(&Path) -> Result<installed::ResolvedPreset, ModelError>,
    ) -> Result<Value, ModelError> {
        let mut report = ImportReport::default();
        let mut read = Vec::new();
        // The filaments' materials, merged after all are read (mitcad#1054),
        // each with its preset's file and choice.
        let mut materials: Vec<(Material, Option<Appearance>)> = Vec::new();
        let mut material_files: Vec<(String, SameName)> = Vec::new();
        for choice in presets {
            let file = choice
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            // The installed preset (and those it inherits from) read in the
            // application's process: a panic of the reader is its error
            // (mitcad#922), not an abort of the application.
            let imported = read_preset(dialect, &choice.path, &mut *reader)?;
            report.mapped.extend(imported.report.mapped);
            report.kept.extend(imported.report.kept);
            report.left_out.extend(imported.report.left_out);
            report.problems.extend(imported.report.problems);
            report.filaments.extend(imported.report.filaments);
            let items = imported
                .printers
                .into_iter()
                .chain(imported.processes)
                .map(ItemData::Profile);
            for item in items {
                read.push(PresetItem {
                    item,
                    file: file.clone(),
                    same: choice.same,
                });
            }
            for material in imported.materials {
                materials.push(material);
                material_files.push((file.clone(), choice.same));
            }
        }
        // One filament's presets as one material, only the printers chosen
        // (mitcad#1054); each with the file and the choice of its first.
        let (merged, into_merged) = filaments::merge_filaments(materials, printers);
        let mut firsts: Vec<Option<(String, SameName)>> = vec![None; merged.len()];
        for (i, slot) in into_merged.iter().enumerate() {
            if let Some(m) = slot
                && firsts[*m].is_none()
            {
                firsts[*m] = Some(material_files[i].clone());
            }
        }
        for ((material, appearance), first) in merged.into_iter().zip(firsts) {
            let (file, same) = first.unwrap_or_default();
            read.push(PresetItem {
                item: ItemData::Material {
                    material,
                    appearances: appearance.into_iter().collect(),
                },
                file,
                same,
            });
        }
        if read.is_empty() {
            return Err(invalid(
                "none of the presets is for the printers and nozzles chosen",
            ));
        }
        let libraries = if into.is_some() {
            self.print_libraries(project)
        } else {
            Libraries::default()
        };
        // Which override an existing item, which come in (copies renamed).
        let mut overrides: Vec<(Existing, PresetItem)> = Vec::new();
        let mut added: Vec<PresetItem> = Vec::new();
        let mut copied = Vec::new();
        let mut batch: Vec<(ItemKind, String)> = Vec::new();
        for mut entry in read {
            let kind = entry.item.kind();
            let name = entry.item.name().to_owned();
            let existing = self.same_named(&libraries, into, kind, &name);
            let overridden_already = existing.as_ref().is_some_and(|e| {
                overrides
                    .iter()
                    .any(|(o, r)| r.item.kind() == kind && o.id == e.id)
            });
            if let Some(existing) = existing.clone()
                && entry.same == SameName::Override
                && !overridden_already
            {
                batch.push((kind, name));
                overrides.push((existing, entry));
                continue;
            }
            let in_batch = |n: &str| batch.iter().any(|(k, b)| *k == kind && same_name(b, n));
            if existing.is_some() || in_batch(&name) {
                let taken =
                    |n: &str| in_batch(n) || self.same_named(&libraries, into, kind, n).is_some();
                let free = free_name(&name, taken);
                copied.push(json!({"kind": kind.id(), "name": free, "from": name}));
                rename(&mut entry.item, free);
            }
            batch.push((kind, entry.item.name().to_owned()));
            added.push(entry);
        }
        let plan = Plan {
            label: format!("Import Presets of {}", dialect.name()),
            dialect,
            overrides,
            added,
            copied,
            report: report.to_json(),
        };
        match into {
            None => self.import_presets_into_design(plan),
            Some(library) => self.import_presets_into_library(plan, &libraries, library),
        }
    }

    fn import_presets_into_design(&mut self, plan: Plan) -> Result<Value, ModelError> {
        let Plan {
            label,
            dialect,
            overrides,
            added,
            copied,
            report,
        } = plan;
        let made = self.as_one_step(move |doc| {
            let mut overridden = Vec::new();
            let mut listed: Vec<(ItemKind, String)> = Vec::new();
            for (existing, entry) in overrides {
                let kind = entry.item.kind();
                match entry.item {
                    ItemData::Profile(profile) => {
                        doc.edit_print_profile(
                            &existing.id,
                            &ProfileChange {
                                values: Some(profile.values),
                                slicer: Some(slicer_change(&profile.slicer)),
                                user_presets: profile.user_presets,
                                ..ProfileChange::default()
                            },
                        )?;
                    }
                    ItemData::Material {
                        material,
                        appearances,
                    } => {
                        // Its appearance too (mitcad#1053): the colour is
                        // the appearance's, the one an imported filament
                        // carries (mitcad#1067's list of one).
                        let appearance = appearances.into_iter().next();
                        let look = match appearance {
                            Some(look) => Some(doc.apply_with(|state| {
                                let id = state.add_item_appearance(&look);
                                Ok((format!("Edit Material {}", existing.name), id, false))
                            })?),
                            None => None,
                        };
                        doc.edit_material(
                            &existing.id,
                            &MaterialChange {
                                density: Some(material.density),
                                appearance: look.map(Some),
                                filament: Some(material.filament),
                                user_presets: material.user_presets,
                                variants: (!material.variants.is_empty())
                                    .then_some(material.variants),
                                ..MaterialChange::default()
                            },
                        )?;
                    }
                }
                overridden
                    .push(json!({"kind": kind.id(), "id": existing.id, "name": existing.name}));
                listed.push((kind, existing.id));
            }
            // The new ones last: the step is named as the import.
            let ids = doc.apply_with(move |state| {
                let mut ids = Vec::new();
                for entry in added {
                    let origin = MaterialOrigin {
                        library: IMPORT_ORIGIN.to_owned(),
                        id: entry.file,
                        version: None,
                        declined: None,
                    };
                    let kind = entry.item.kind();
                    let id = match entry.item {
                        ItemData::Profile(mut profile) => {
                            profile.origin = Some(origin);
                            state.add_print_profile(profile)
                        }
                        ItemData::Material {
                            mut material,
                            appearances,
                        } => {
                            material.origin = Some(origin);
                            state.put_material(material, &appearances, false)
                        }
                    };
                    ids.push((kind, id));
                }
                Ok((label, ids, false))
            })?;
            listed.extend(ids);
            Ok((listed, overridden))
        })?;
        let (listed, overridden) = made;
        let named = |kind: ItemKind| -> Vec<Value> {
            listed
                .iter()
                .filter(|(k, _)| *k == kind)
                .map(|(_, id)| {
                    let name = match kind {
                        ItemKind::Material => self.material(id).map(|m| m.name.clone()),
                        _ => self.print_profile(id).map(|p| p.name.clone()),
                    };
                    json!({"id": id, "name": name})
                })
                .collect()
        };
        Ok(json!({
            "dialect": dialect.id(),
            "into": "design",
            "printers": named(ItemKind::Printer),
            "processes": named(ItemKind::Process),
            "materials": named(ItemKind::Material),
            "overridden": overridden,
            "copied": copied,
            "report": report,
        }))
    }

    fn import_presets_into_library(
        &mut self,
        plan: Plan,
        libraries: &Libraries,
        library: LibraryKind,
    ) -> Result<Value, ModelError> {
        let Plan {
            label,
            dialect,
            overrides,
            added,
            copied,
            report,
        } = plan;
        let folder = library_folder(libraries, library)?;
        // New items under ids no library has for their kind, version 1.
        let mut taken: Vec<(ItemKind, String)> = libraries
            .items
            .iter()
            .map(|i| (i.data.kind(), i.data.id().to_owned()))
            .collect();
        let mut files = Vec::new();
        let mut items = Vec::new();
        for entry in added {
            let mut item = entry.item;
            let kind = item.kind();
            let base = match &item {
                ItemData::Profile(profile) => slug(&profile.name),
                ItemData::Material { material, .. } => material.id.clone(),
            };
            let id = free_id(&base, |id| taken.iter().any(|(k, t)| *k == kind && t == id));
            taken.push((kind, id.clone()));
            set_id(&mut item, id);
            item.set_version(1);
            let file = FileWrite::item(&folder, &item);
            items.push(json!({
                "kind": kind.id(),
                "id": item.id(),
                "name": item.name(),
                "version": 1,
                "path": file.path().to_string_lossy(),
            }));
            files.push(file);
        }
        let overridden = self.as_one_step(|doc| {
            let mut overridden = Vec::new();
            for (existing, entry) in overrides {
                let kind = entry.item.kind();
                let (path, version) = match entry.item {
                    ItemData::Profile(profile) => doc.edit_library_profile(
                        libraries,
                        library,
                        &existing.id,
                        &ProfileChange {
                            kind: Some(profile.kind),
                            values: Some(profile.values),
                            slicer: Some(slicer_change(&profile.slicer)),
                            user_presets: profile.user_presets,
                            ..ProfileChange::default()
                        },
                    )?,
                    ItemData::Material {
                        material,
                        appearances,
                    } => {
                        // Its appearance too (mitcad#1053), carried by the
                        // library's file (the one of mitcad#1067's list an
                        // imported filament carries); the design's copies
                        // of the item need it in the design.
                        let appearance = appearances.into_iter().next();
                        let copies = !doc
                            .state
                            .copies_of(library, ItemKind::Material, &existing.id)
                            .is_empty();
                        let (look, carried) = match appearance {
                            Some(look) if copies => {
                                let id = doc.apply_with(|state| {
                                    let id = state.add_item_appearance(&look);
                                    Ok((format!("Edit Material {}", existing.name), id, false))
                                })?;
                                // The design's (under a free id when the
                                // design had another of its id), over the
                                // one the file carried.
                                let placed = doc.appearance(&id).cloned();
                                (Some(id), placed)
                            }
                            Some(look) => (Some(look.id.clone()), Some(look)),
                            None => (None, None),
                        };
                        let written = doc.edit_library_material_carrying(
                            libraries,
                            library,
                            &existing.id,
                            &MaterialChange {
                                density: Some(material.density),
                                appearance: look.map(Some),
                                filament: Some(material.filament),
                                user_presets: material.user_presets,
                                // The variants per printer and nozzle
                                // (mitcad#1054) as the merged preset gives
                                // them.
                                variants: (!material.variants.is_empty())
                                    .then_some(material.variants),
                                ..MaterialChange::default()
                            },
                            carried.as_ref(),
                            &[],
                        )?;
                        (written.path, written.version)
                    }
                };
                overridden.push(json!({
                    "kind": kind.id(),
                    "id": existing.id,
                    "name": existing.name,
                    "version": version,
                    "path": path.to_string_lossy(),
                }));
            }
            // The new files last: the step is named as the import.
            doc.with_files(label, files, |_| Ok(()))?;
            Ok(overridden)
        })?;
        items.extend(overridden.iter().cloned());
        Ok(json!({
            "dialect": dialect.id(),
            "into": library.id(),
            "items": items,
            "overridden": overridden,
            "copied": copied,
            "report": report,
        }))
    }
}
