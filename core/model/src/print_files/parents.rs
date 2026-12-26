// SPDX-License-Identifier: MIT
//! The presets a 3MF project's blocks (its process, each filament, its
//! printer) inherit from, and the keys that differ from them (mitcad#6767).
//!
//! A slicer lays a block over the **system** preset the project names for
//! it and takes that preset's value for every key the project does not
//! list as differing (see the key map's module documentation). A design
//! names presets of the slicer's own, which are their own parents and list
//! every key written, or the user's, whose parent and own keys the import
//! kept ([`super::user_preset`]). A user preset lists the keys it sets
//! itself and those whose written value the design changed from the
//! imported one. Where its system preset is not known, or its name is only
//! lent from another member of the Bambu family (whose presets of the same
//! name may hold other values), every key written is listed.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::bambu::{BED_TYPE, plate_fallback};
use super::user_preset::{self, UserPreset};
use super::{FilamentValues, Shared, defs_in, dialect_texts, source};
use crate::document::{EffectivePrint, PrintFrom};
use crate::print_keys::{self, Dialect, PrintSet};
use crate::print_profile::value_source;

/// The key that names a layer's preset.
fn id_key(set: PrintSet) -> &'static str {
    match set {
        PrintSet::Printer => "printer_settings_id",
        PrintSet::Process => "print_settings_id",
        PrintSet::Filament => "filament_settings_id",
    }
}

/// The user preset the settings name for a layer in a project of
/// `dialect`, and whether it is that slicer's own (not lent).
fn user_preset_of(
    settings: Option<&EffectivePrint>,
    set: PrintSet,
    dialect: Dialect,
) -> Option<(&UserPreset, bool)> {
    let settings = settings?;
    let values = match set {
        PrintSet::Filament => &settings.filament,
        PrintSet::Printer | PrintSet::Process => &settings.values,
    };
    let (names, _) = values.get(id_key(set))?;
    let slicer = value_source(names, dialect)?;
    let preset = settings.user_presets.of(set).get(slicer.id())?;
    Some((preset, slicer == dialect))
}

/// The preset a layer's block inherits from in a project of `dialect`:
/// the system preset of the user preset the settings name (empty when it
/// is not known), else the preset they name itself, else nothing.
pub(super) fn parent(settings: Option<&EffectivePrint>, set: PrintSet, dialect: Dialect) -> String {
    match user_preset_of(settings, set, dialect) {
        Some((preset, _)) => preset.inherits.clone(),
        None => settings.and_then(|s| s.dialect_text(id_key(set), dialect)),
    }
    .unwrap_or_default()
}

/// A block of a user preset: what it lists as differing from the preset it
/// inherits from.
pub(super) struct Block<'a> {
    preset: &'a UserPreset,
    /// Every key written is listed.
    every: bool,
    /// The slicer's texts of the imported values, by the slicer's key.
    imported: BTreeMap<String, String>,
}

impl Block<'_> {
    /// Whether the slicer takes the keys not listed from the block's
    /// system preset, one of its own.
    pub(super) fn has_parent(&self) -> bool {
        !self.every
    }

    /// Whether a key of the map written as `text` is listed (None: the
    /// design sets none, and the project leaves it to the printer).
    pub(super) fn lists(&self, key: &str, text: Option<&str>) -> bool {
        if self.every {
            return text.is_some();
        }
        self.preset.own.contains(key) || self.imported.get(key).map(String::as_str) != text
    }

    /// Whether a slicer's own key, kept as `text`, is listed.
    fn lists_kept(&self, key: &str, text: &str) -> bool {
        self.every
            || self.preset.own.contains(key)
            || self.preset.slicer.get(key).map(String::as_str) != Some(text)
    }
}

/// The blocks of a project that are user presets'; none for the others.
pub(super) struct Blocks<'a> {
    pub(super) printer: Option<Block<'a>>,
    pub(super) process: Option<Block<'a>>,
    /// By filament slot.
    pub(super) filaments: Vec<Option<Block<'a>>>,
}

impl<'a> Blocks<'a> {
    /// Those of a Bambu-family project. `kept_printer`: the printer's block
    /// is one kept from a project, which says itself what it inherits from.
    pub(super) fn of(shared: &Shared<'a>, kept_printer: bool) -> Blocks<'a> {
        let dialect = shared.dialect;
        let first = shared.parts.first().map(|p| p.settings);
        let named = |settings: Option<&'a EffectivePrint>, set: PrintSet| -> Option<Block<'a>> {
            let (preset, own) = user_preset_of(settings, set, dialect)?;
            Some(Block {
                preset,
                every: !own || preset.inherits.is_none(),
                imported: BTreeMap::new(),
            })
        };
        let mut printer = named(first, PrintSet::Printer).filter(|_| !kept_printer);
        let mut process = named(first, PrintSet::Process);
        // The imported values are read among the others the project has, as
        // the written ones are (a width in percent of the nozzle).
        let mut context = shared.values.clone();
        for block in [&printer, &process].into_iter().flatten() {
            if !block.every {
                context.extend(block.preset.values.clone());
            }
        }
        for (block, set) in [
            (&mut printer, PrintSet::Printer),
            (&mut process, PrintSet::Process),
        ] {
            let Some(block) = block.as_mut().filter(|b| !b.every) else {
                continue;
            };
            for (def, value) in defs_in(set, &block.preset.values) {
                let texts = dialect_texts(dialect, def, value, &context, &mut Vec::new());
                let texts = texts.into_iter().map(|(key, text)| (key.to_owned(), text));
                block.imported.extend(texts);
            }
        }
        let slots = shared.slot_settings.iter().copied();
        let filaments = slots
            .map(|settings| {
                let mut block = named(Some(settings), PrintSet::Filament)?;
                if !block.every {
                    block.imported = filament_texts(dialect, &block.preset.values);
                }
                Some(block)
            })
            .collect();
        Blocks {
            printer,
            process,
            filaments,
        }
    }

    /// The slicer's own keys of the project `config` that the user presets'
    /// blocks list, each with its block's entry (0 the process's, a
    /// filament's its slot from 1, `usize::MAX` the printer's). `raw`: the
    /// printer's own block, written before the kept texts.
    pub(super) fn kept_keys(
        &self,
        config: &Map<String, Value>,
        shared: &Shared<'_>,
        raw: Option<&BTreeMap<String, Value>>,
        per_slot: &BTreeSet<String>,
    ) -> Vec<(usize, String)> {
        let dialect = shared.dialect;
        // The bed surface is no preset's setting (mitcad#5785).
        let setting = |key: &str| user_preset::is_setting(key) && key != BED_TYPE;
        let mut out = Vec::new();
        if let (Some(block), Some(raw)) = (&self.printer, raw) {
            for key in raw.keys() {
                if setting(key)
                    && config.contains_key(key)
                    && (block.every || block.preset.own.contains(key))
                {
                    out.push((usize::MAX, key.clone()));
                }
            }
        }
        for (slot, settings) in shared.slot_settings.iter().enumerate() {
            let Some(keys) = settings.slicer.get(dialect.id()) else {
                continue;
            };
            for (key, (text, from)) in keys {
                let material = matches!(from, PrintFrom::Material(_));
                // The profiles' and levels' are the first slot's.
                if (!material && slot > 0)
                    || !setting(key)
                    || source::project_scalar(dialect, key)
                    || !config.contains_key(key)
                {
                    continue;
                }
                let (entry, block) = if material {
                    if !per_slot.contains(key)
                        || source::PRESET_APPLICABILITY.contains(&key.as_str())
                    {
                        continue;
                    }
                    let block = self.filaments.get(slot).and_then(Option::as_ref);
                    (slot + 1, block)
                } else {
                    match kept_layer(settings, key, from) {
                        PrintSet::Printer if raw.is_some_and(|raw| raw.contains_key(key)) => {
                            continue;
                        }
                        PrintSet::Printer => (usize::MAX, self.printer.as_ref()),
                        PrintSet::Process => (0, self.process.as_ref()),
                        PrintSet::Filament => continue,
                    }
                };
                if block.is_some_and(|b| b.lists_kept(key, text)) {
                    out.push((entry, key.clone()));
                }
            }
        }
        out
    }
}

/// The layer a kept key of the printer, the process or a level belongs to.
fn kept_layer(settings: &EffectivePrint, key: &str, from: &PrintFrom) -> PrintSet {
    let is = |chosen: &Option<(String, crate::properties::PropertyOwner)>, id: &String| {
        chosen.as_ref().is_some_and(|(chosen, _)| chosen == id)
    };
    match from {
        PrintFrom::Profile { profile, .. } if is(&settings.printer, profile) => PrintSet::Printer,
        PrintFrom::Profile { profile, .. } if is(&settings.process, profile) => PrintSet::Process,
        _ => source::leftover_set(key),
    }
}

/// The slicer's texts of a filament's imported values, as the export
/// writes a slot's.
fn filament_texts(dialect: Dialect, values: &BTreeMap<String, Value>) -> BTreeMap<String, String> {
    let filament: FilamentValues = values
        .iter()
        .map(|(key, value)| {
            let from = PrintFrom::Material(String::new());
            (key.clone(), (value.clone(), from))
        })
        .collect();
    let mut out = BTreeMap::new();
    for def in print_keys::keys_in(PrintSet::Filament) {
        let Some(dk) = def.dialect(dialect) else {
            continue;
        };
        let value = values
            .get(def.key)
            .cloned()
            .or_else(|| plate_fallback(def.key, &filament));
        let text = value
            .and_then(|value| {
                dialect_texts(dialect, def, &value, values, &mut Vec::new())
                    .into_iter()
                    .find(|(key, _)| *key == dk.key)
            })
            .map(|(_, text)| text)
            .or_else(|| (def.key == "filament_type").then(|| "PLA".to_owned()));
        if let Some(text) = text {
            out.insert(dk.key.to_owned(), text);
        }
    }
    out
}
