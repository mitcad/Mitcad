// SPDX-License-Identifier: MIT
//! Importing a slicer's print settings (mitcad#640, part 5,
//! [`crate::print_files`]): a 3MF project's, a preset's or a bundle's
//! printer, process and filaments into the design (as profiles and
//! materials whose origin is the file; the design's root chooses the
//! printer and the process, as values of the source `3mf`) or into the
//! user's or the project's library.

use std::path::Path;

use serde_json::{Value, json};

use super::{Document, ModelError, invalid};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
use crate::material::MaterialOrigin;
use crate::print_files::installed::{self, PresetEnv};
use crate::print_files::{self, Imported};
use crate::print_keys::Dialect;
use crate::print_library::{ItemData, ItemKind, LibraryKind, item_path};
use crate::print_nozzles::{ImportedNozzles, NozzleAssignment};
use crate::print_profile::ProfileKind;
use crate::properties::{PropertyOwner, Source};

/// The library an import's copies name as their origin.
pub const IMPORT_ORIGIN: &str = "3mf";

/// What an import says to agents when the target of the project's nozzle
/// assignments is theirs to choose (mitcad#6676).
const CHOOSE_PLATES: &str = "the project's nozzle assignments are not in the design yet: choose \
     the plate each of them is for and set its nozzles with edit_print_plate (without plate in \
     a design that has no print plates)";

/// Reads a slicer's settings file. A panic of the reader (of a 3MF
/// package, a preset or a bundle) is its error (mitcad#922): it runs in
/// the application's process. A Bambu-family preset that inherits from
/// another (`inherits`) or includes templates (`include`, mitcad#2008) is
/// read with every value of its chain and its templates filled in
/// (mitcad#1053): from the slicer data folder it lies in, else from the
/// installed slicers' system presets ([`installed::resolve_preset_file`]).
pub fn read_print_file(path: &str, dialect: Option<Dialect>) -> Result<Imported, ModelError> {
    let data = std::fs::read(path).map_err(|e| invalid(format!("cannot read {path}: {e}")))?;
    let name = Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path);
    crate::reader_guard::catch_panic(
        path,
        || {
            let resolved = if inherits_another(name, &data) {
                let folders = installed::slicer_folders(&PresetEnv::current());
                installed::resolve_preset_file(Path::new(path), &folders, dialect)
                    .map_err(|e| invalid(format!("{name}: {e}")))?
            } else {
                None
            };
            let Some(mut resolved) = resolved else {
                return print_files::read_file(name, &data, dialect)
                    .map_err(|e| invalid(format!("{name}: {e}")));
            };
            let text = Value::Object(std::mem::take(&mut resolved.map)).to_string();
            let mut imported = print_files::read_file(name, text.as_bytes(), dialect)
                .map_err(|e| invalid(format!("{name}: {e}")))?;
            imported.resolved_from(&resolved);
            Ok(imported)
        },
        ModelError::Invalid,
    )
}

/// Whether a file is a Bambu-family preset (`.json`) that names a preset
/// it inherits from, or templates it includes (mitcad#2008).
fn inherits_another(name: &str, data: &[u8]) -> bool {
    if !name.to_ascii_lowercase().ends_with(".json") {
        return false;
    }
    serde_json::from_slice::<serde_json::Map<String, Value>>(data)
        .is_ok_and(|map| installed::builds_on_another(&map))
}

impl<K: Kernel> Document<K> {
    /// Looks printer presets up for the 3MF export in `folders` instead of
    /// the installed slicers' data folders (mitcad#2207; None: the
    /// installed ones again). Runtime context: not part of the design, not
    /// undone.
    pub fn set_slicer_folders(&mut self, folders: Option<Vec<installed::SlicerFolder>>) {
        self.slicer_folders = folders;
    }

    /// The slicers' data folders the export looks printer presets up in:
    /// those set ([`Document::set_slicer_folders`]), else the installed
    /// slicers'.
    pub fn slicer_folders(&self) -> Vec<installed::SlicerFolder> {
        match &self.slicer_folders {
            Some(folders) => folders.clone(),
            None => installed::slicer_folders(&PresetEnv::current()),
        }
    }

    /// The extruders of the design's printer (`printer`, the settings of
    /// the export's first part) as the Bambu-family slicer `dialect` loads
    /// it (mitcad#2207): from the slicer's own preset of the printer, found
    /// by the name the project gives it (`printer_settings_id`, else the
    /// profile's name), the preset its kept block inherits from, or its
    /// `printer_model` ([`installed::printer_extruders`]). A printer named
    /// only by a system preset keeps one nozzle diameter, while the slicer
    /// loads the preset's extruders. None for another slicer, or when no
    /// preset is found.
    pub(crate) fn printer_extruders(
        &self,
        dialect: Dialect,
        printer: Option<&crate::document::EffectivePrint>,
    ) -> Option<usize> {
        let (names, model) = Self::printer_preset_names(dialect, printer)?;
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        installed::printer_extruders(&self.slicer_folders(), dialect, &names, model.as_deref())
    }

    /// What the export takes from the slicer's own preset of the design's
    /// printer (`printer`, the settings of the export's first part): its
    /// extruders ([`Document::printer_extruders`], mitcad#2207) and, for
    /// Bambu Studio, its values of [`print_files::PRESET_PRINTER_KEYS`]
    /// the design's printer does not keep (mitcad#5785), from the same
    /// preset, and whether that preset was found (mitcad#6448). Nothing
    /// for another slicer, or when no preset is found.
    pub(crate) fn slicer_printer(
        &self,
        dialect: Dialect,
        printer: Option<&crate::document::EffectivePrint>,
    ) -> print_files::SlicerPrinter {
        let mut out = print_files::SlicerPrinter {
            extruders: self.printer_extruders(dialect, printer),
            ..print_files::SlicerPrinter::default()
        };
        if dialect != Dialect::BambuStudio {
            return out;
        }
        let Some(effective) = printer else {
            return out;
        };
        let kept = |key: &str| {
            effective
                .raw
                .get(dialect.id())
                .is_some_and(|raw| raw.contains_key(key))
                || effective
                    .slicer
                    .get(dialect.id())
                    .is_some_and(|keys| keys.contains_key(key))
        };
        let missing: Vec<&str> = print_files::PRESET_PRINTER_KEYS
            .iter()
            .copied()
            .filter(|key| !kept(key))
            .collect();
        if missing.is_empty() {
            return out;
        }
        if let Some((names, model)) = Self::printer_preset_names(dialect, printer) {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            if let Some(values) = installed::printer_preset_values(
                &self.slicer_folders(),
                dialect,
                &names,
                model.as_deref(),
                &missing,
            ) {
                out.values = values;
                out.preset_found = true;
            }
        }
        out
    }

    /// The names a Bambu-family slicer's preset of the design's printer
    /// may have (the project's `printer_settings_id`, else the profile's
    /// name; the kept block's preset and the one it inherits from) and its
    /// `printer_model`; None for another slicer or a printer named by
    /// neither.
    fn printer_preset_names(
        dialect: Dialect,
        printer: Option<&crate::document::EffectivePrint>,
    ) -> Option<(Vec<String>, Option<String>)> {
        if !dialect.bambu_family() {
            return None;
        }
        let printer = printer?;
        let raw = printer.raw.get(dialect.id());
        let raw_text = |key: &str| {
            raw.and_then(|r| r.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let names: Vec<String> = [
            printer
                .dialect_text("printer_settings_id", dialect)
                .or_else(|| printer.printer_name.clone()),
            raw_text("printer_settings_id"),
            raw_text("@inherits"),
        ]
        .into_iter()
        .flatten()
        .filter(|n| !n.trim().is_empty())
        .collect();
        let model = printer
            .dialect_text("printer_model", dialect)
            .or_else(|| raw_text("printer_model"))
            .filter(|m| !m.trim().is_empty());
        if names.is_empty() && model.is_none() {
            return None;
        }
        Some((names, model))
    }

    /// Imports a slicer's print settings from `path`: into the design (one
    /// undo step; `choose`: the root chooses the printer and the process
    /// read), or into the user's or the project's library (`into`; the
    /// design does not change). The answer lists what was made and the
    /// import's report.
    pub fn import_print_settings(
        &mut self,
        path: &str,
        dialect: Option<Dialect>,
        into: Option<LibraryKind>,
        project: Option<&Path>,
        choose: bool,
    ) -> Result<Value, ModelError> {
        self.import_print_settings_read(
            path,
            read_print_file(path, dialect)?,
            into,
            project,
            choose,
        )
    }

    /// Imports already read settings. The caller controls all source reads;
    /// passing no library target changes only the document.
    ///
    /// **Nozzle assignments** (mitcad#6676): the plates of a Bambu Studio
    /// project whose filaments are assigned to nozzles by hand. Into the
    /// design, one mapping (every such plate's alike) goes with the choice
    /// of the profiles (`choose`) to the design's build, or to its one
    /// print plate; otherwise the target is the user's to say, and the
    /// answer's `nozzle_assignments` gives each plate's under `choose`,
    /// ready for `edit_print_plate`. A library keeps none, and the report
    /// says so.
    pub fn import_print_settings_read(
        &mut self,
        path: &str,
        mut imported: Imported,
        into: Option<LibraryKind>,
        project: Option<&Path>,
        choose: bool,
    ) -> Result<Value, ModelError> {
        // One filament's presets (a bundle's) as one material with a
        // variant per printer and nozzle (mitcad#1054).
        imported.merge_filaments(None);
        if imported.printers.is_empty()
            && imported.processes.is_empty()
            && imported.materials.is_empty()
        {
            return Err(invalid(format!("{path} has no print settings")));
        }
        let file = Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(path)
            .to_owned();
        let nozzles = std::mem::take(&mut imported.nozzles);
        if into.is_some() && !nozzles.is_empty() {
            imported.report.left_out.push(
                "the nozzle assignments of the plates (a library keeps no plates: import into \
                 the design to use them)"
                    .to_owned(),
            );
        }
        let report = imported.report.to_json();
        let dialect_id = imported.dialect.map(|d| d.id());
        match into {
            Some(LibraryKind::Base) => Err(invalid(
                "the base library is MitCad's component library: import into the user's or the project's",
            )),
            Some(library) => {
                let libraries = self.print_libraries(project);
                let folder = libraries
                    .folder(library)
                    .ok_or_else(|| {
                        invalid(match library {
                            LibraryKind::Project => "the design is in no project",
                            _ => "there is no user library folder",
                        })
                    })?
                    .to_path_buf();
                let mut items: Vec<ItemData> = Vec::new();
                items.extend(imported.printers.into_iter().map(ItemData::Profile));
                items.extend(imported.processes.into_iter().map(ItemData::Profile));
                items.extend(
                    imported
                        .materials
                        .into_iter()
                        .map(|(material, appearance)| ItemData::Material {
                            material,
                            appearances: appearance.into_iter().collect(),
                        }),
                );
                let mut written = Vec::new();
                for mut item in items {
                    let kind = item.kind();
                    let version = libraries
                        .find(Some(library), kind, item.id())
                        .map_or(0, |i| i.data.version())
                        + 1;
                    match &mut item {
                        ItemData::Material { material, .. } => material.version = Some(version),
                        ItemData::Profile(profile) => profile.version = Some(version),
                    }
                    let target = folder.join(item_path(kind, item.id()));
                    if let Some(parent) = target.parent() {
                        std::fs::create_dir_all(parent).map_err(|e| {
                            invalid(format!("cannot make {}: {e}", parent.display()))
                        })?;
                    }
                    std::fs::write(&target, item.text())
                        .map_err(|e| invalid(format!("cannot write {}: {e}", target.display())))?;
                    written.push(json!({
                        "kind": kind.id(),
                        "id": item.id(),
                        "name": item.name(),
                        "version": version,
                        "path": target.to_string_lossy(),
                    }));
                }
                Ok(json!({
                    "dialect": dialect_id,
                    "into": library.id(),
                    "items": written,
                    "report": report,
                }))
            }
            None => {
                let origin = MaterialOrigin {
                    library: IMPORT_ORIGIN.to_owned(),
                    id: file.clone(),
                    version: None,
                    declined: None,
                };
                let label = format!("Import Print Settings {file}");
                // Where the nozzle assignments go (mitcad#6676): a plate's
                // id, or none for the build; no target: the user says.
                let one_mapping = nozzles
                    .first()
                    .is_some_and(|f| nozzles.iter().all(|n| n.filaments == f.filaments));
                let plates = &self.state.print_plates;
                let target: Option<Option<String>> = (choose && one_mapping && plates.len() <= 1)
                    .then(|| plates.first().map(|p| p.id.clone()));
                let applied = target.clone();
                let made = self.apply_with(move |state| {
                    let mut printers = Vec::new();
                    for mut profile in imported.printers {
                        profile.origin = Some(origin.clone());
                        printers.push(state.add_print_profile(profile));
                    }
                    let mut processes = Vec::new();
                    for mut profile in imported.processes {
                        profile.origin = Some(origin.clone());
                        processes.push(state.add_print_profile(profile));
                    }
                    let mut materials = Vec::new();
                    for (mut material, appearance) in imported.materials {
                        material.origin = Some(origin.clone());
                        materials.push(state.put_material(material, appearance.as_slice(), false));
                    }
                    // The project's purge table: its materials' pairs set by
                    // hand (mitcad#705).
                    for (from, to, volume) in imported.purge {
                        if let (Some(from), Some(to)) = (materials.get(from), materials.get(to))
                            && from != to
                        {
                            state.set_purge_override(from, to, Some(volume));
                        }
                    }
                    // Each plate's nozzles by its filaments' materials here.
                    let nozzles: Vec<(ImportedNozzles, Vec<NozzleAssignment>)> = nozzles
                        .into_iter()
                        .map(|plate| {
                            let mut own: Vec<NozzleAssignment> = Vec::new();
                            for &(filament, nozzle, volume) in &plate.filaments {
                                if let Some(material) = materials.get(filament)
                                    && !own.iter().any(|a| a.material == *material)
                                {
                                    own.push(NozzleAssignment {
                                        material: material.clone(),
                                        appearance: None,
                                        nozzle,
                                        volume,
                                    });
                                }
                            }
                            (plate, own)
                        })
                        .collect();
                    if let (Some(plate), Some((_, own))) = (target, nozzles.first()) {
                        state.put_nozzles(plate, own.clone());
                    }
                    let root = PropertyOwner::Component(ComponentUid::ROOT);
                    if choose {
                        if let Some(id) = printers.first() {
                            state.choose_print_profile(
                                root,
                                ProfileKind::Printer,
                                id,
                                Source::ThreeMf,
                            );
                        }
                        if let Some(id) = processes.first() {
                            state.choose_print_profile(
                                root,
                                ProfileKind::Process,
                                id,
                                Source::ThreeMf,
                            );
                        }
                    }
                    Ok((label, (printers, processes, materials, nozzles), false))
                })?;
                let (printers, processes, materials, nozzles) = made;
                let named = |ids: &[String], kind: ItemKind| -> Vec<Value> {
                    ids.iter()
                        .map(|id| {
                            let name = match kind {
                                ItemKind::Material => self.material(id).map(|m| m.name.clone()),
                                _ => self.print_profile(id).map(|p| p.name.clone()),
                            };
                            json!({"id": id, "name": name})
                        })
                        .collect()
                };
                // Each material with its colour (its default appearance's,
                // `#RRGGBB`, or `#RRGGBBAA` for one kept with its alpha,
                // mitcad#6675) and the file it came from (its origin), so
                // that two filaments of one name are told apart
                // (mitcad#1728).
                let materials: Vec<Value> = materials
                    .iter()
                    .map(|id| {
                        let material = self.material(id);
                        let colour = material
                            .and_then(|m| m.appearance_list().into_iter().next())
                            .and_then(|look| self.appearance(&look))
                            .map(|look| look.filament_colour());
                        let source = material
                            .and_then(|m| m.origin.as_ref())
                            .map_or_else(|| file.clone(), |origin| origin.id.clone());
                        json!({
                            "id": id,
                            "name": material.map(|m| m.name.clone()),
                            "colour": colour,
                            "source": source,
                        })
                    })
                    .collect();
                let mut out = json!({
                    "dialect": dialect_id,
                    "into": "design",
                    "printers": named(&printers, ItemKind::Printer),
                    "processes": named(&processes, ItemKind::Process),
                    "materials": materials,
                    "chosen": choose,
                    "report": report,
                });
                if !nozzles.is_empty() {
                    out["nozzle_assignments"] = match applied {
                        Some(plate) => json!({
                            "plate": plate,
                            "nozzles": self.nozzles_json(
                                self.nozzle_assignments(plate.as_deref()),
                            ),
                        }),
                        None => {
                            let choose: Vec<Value> = nozzles
                                .iter()
                                .map(|(plate, own)| {
                                    json!({
                                        "number": plate.number,
                                        "name": plate.name,
                                        "nozzles": own,
                                    })
                                })
                                .collect();
                            json!({"choose": choose, "message": CHOOSE_PLATES})
                        }
                    };
                }
                Ok(out)
            }
        }
    }
}
