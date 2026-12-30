// SPDX-License-Identifier: MIT
//! Slicers' settings files (mitcad#640, part 5): reading a slicer's print
//! settings into printer and process profiles and materials, and writing
//! a design's effective settings into the 3MF a slicer opens, in the
//! slicer's dialect ([`crate::print_keys`]).
//!
//! **Import** ([`read_file`]) reads settings only, never geometry:
//!
//! - a 3MF project: the Bambu Studio family's
//!   `Metadata/project_settings.config` (JSON; the dialect by the model's
//!   `Application`), PrusaSlicer's `Metadata/Slic3r_PE.config` (`; key =
//!   value` lines) or UltiMaker Cura's stacks under `Cura/` (INI: the
//!   global and extruder stacks and the instance containers the file
//!   carries, the nearest container first, and the materials' own files);
//! - a Bambu-family preset (`.json`) or exported bundle (a zip of
//!   presets), a PrusaSlicer configuration (`.ini`) or config bundle
//!   (`[print:...]`, `[filament:...]`, `[printer:...]` sections, with
//!   `inherits` within the bundle).
//!
//! Each gives one printer and one process profile and one material per
//! filament; keys the map has become Mitcad's values, other keys are kept
//! per slicer as text (and a Bambu-family printer's whole block, raw).
//! Per-object settings and plates do not target Mitcad's geometry: the
//! report counts them as left out, but for the nozzles a Bambu Studio
//! plate assigns to its filaments by hand ([`Imported::nozzles`],
//! mitcad#6676).
//!
//! **Export** ([`export`]) writes each part's effective settings: the
//! values all parts share as the project's, the others per part, a
//! filament slot per distinct material and appearance (mitcad#1055: two
//! colours of one material are two slots of the same values) in the order
//! of first use, its `filament_colour` the appearance's; then a slot per
//! colour of a part's faces coloured on their own, which the Bambu family
//! and PrusaSlicer paint on their triangles (mitcad#4348,
//! [`painting_attribute`]). The Bambu family gets `project_settings.config` with the application
//! metadata its loader needs (see the key map's module documentation) and
//! `model_settings.config` with each part's filament and overrides, those
//! the slicer reads from an object on the object (mitcad#7492,
//! [`Dialect::per_object`]); those it keeps once for the whole project are
//! the project's, the first part's where the parts differ (mitcad#7496,
//! [`Dialect::per_project`]);
//! PrusaSlicer `Slic3r_PE.config` and `Slic3r_PE_model.config` (each body
//! an object of its own there); Cura each part's settings as the mesh
//! object's `cura:` metadata (Cura takes per-model settings; its printer
//! and the global settings stay the user's choice in Cura).
//!
//! **Purge volumes** (mitcad#705, [`crate::print_purge`]): the export writes
//! the table of the filament slots, computed from the materials and the
//! multiplier with the design's overrides, as the Bambu family's
//! `flush_volumes_matrix` (divided by the multiplier, which it writes
//! beside it as `flush_multiplier`; one table and one multiplier per
//! extruder, mitcad#2207: the printer's `nozzle_diameter` entries, or the
//! slicer's own preset's when it has more) and
//! `flush_volumes_vector`, and as PrusaSlicer's `wiping_volumes_matrix`
//! (with `wiping_volumes_use_custom_matrix` on) and
//! `wiping_volumes_extruders`. Cura has no table, and its per-material
//! prime volumes are extruder settings, which its export does not write.
//! The import reads a project's table ([`Imported::purge`]) and keeps none
//! of these keys as the slicer's text.

pub use mitcad_model_leaves::print_colour::hex_rgb;
pub(crate) use mitcad_model_leaves::print_colour::{
    filament_appearance, own_colour_id, plastic_appearance,
};
mod bambu;
pub use bambu::STALE_PRESET;
/// The slicer version the 3MF project files name, for tests (mitcad#777).
#[cfg(any(test, feature = "testing"))]
pub use bambu::version as bambu_version;
mod cura;
// Geometry-only and print-project delivery (mitcad#2008).
mod delivery;
// A body's Infill Zones as modifier volumes (mitcad#6068).
pub(crate) mod infill_zones;
// 100 % infill in a pattern that does not work at it (mitcad#7719).
pub(crate) mod full_infill;
pub use delivery::{
    CURA_NOTE, Capabilities, Common, Delivery, MIXED_NONE_MESSAGE, Readiness, Status, capabilities,
    check_job, choose, chooses, common, delivery_of, prefill, readiness,
};
mod prusa;
pub(crate) use mitcad_model_leaves::print_files::source;
// The installed Bambu-family slicers' own presets (mitcad#830).
pub use mitcad_model_leaves::print_files::installed;
// A filament's presets as one material with variants (mitcad#1054).
pub use mitcad_model_leaves::print_files::filaments;
// A slicer's user presets kept beside their values (mitcad#6767), and the
// presets a project's blocks inherit from.
pub(crate) use mitcad_model_leaves::print_files::user_preset;
mod parents;
// Filament changes and pauses at print heights (mitcad#1596).
mod layer_events;
pub use layer_events::{
    BAMBU_FILE, ChangeExport, LayerAction, LayerEvent, PRUSA_FILE, PlateEvents, WrittenEvent,
};

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::appearance::Appearance;
use crate::document::EffectivePrint;
use crate::material::{self, Material};
use crate::print_keys::{self, Dialect, KeyDef, PrintSet};
use crate::print_nozzles::{ImportedNozzles, NozzleAssignment};
use crate::print_profile::{PrintProfile, ProfileKind, dialect_value, free_id, slug, value_of};
use crate::print_purge::{self, PurgeOverride};

/// What an import read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Imported {
    pub dialect: Option<Dialect>,
    pub printers: Vec<PrintProfile>,
    pub processes: Vec<PrintProfile>,
    /// Materials with the appearance each carries (from its colour).
    pub materials: Vec<(Material, Option<Appearance>)>,
    pub report: ImportReport,
    /// The project's purge volumes (mitcad#705): from a filament to another
    /// (indices of `materials`), in mm³ as the slicer purges them.
    pub purge: Vec<(usize, usize, f64)>,
    /// The project's plates whose filaments are assigned to nozzles by
    /// hand (mitcad#6676), in the project's order.
    pub nozzles: Vec<ImportedNozzles>,
}

/// The presets read before some were read into an [`Imported`]
/// ([`Imported::count`]).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ReadCount {
    printers: usize,
    processes: usize,
    materials: usize,
}

impl Imported {
    /// What a preset file's chain of presets says (mitcad#1053,
    /// [`installed::resolve_preset`]), of a file read with the values of
    /// that chain filled in: the filaments' chains, and the user preset it
    /// is with its system preset and own keys (mitcad#6767).
    pub fn resolved_from(&mut self, preset: &installed::ResolvedPreset) {
        for note in &mut self.report.filaments {
            note.inherits.clone_from(&preset.chain);
            note.missing.clone_from(&preset.missing);
        }
        self.set_user_preset(ReadCount::default(), preset.user.as_ref());
    }

    /// How much was read so far.
    pub(crate) fn count(&self) -> ReadCount {
        ReadCount {
            printers: self.printers.len(),
            processes: self.processes.len(),
            materials: self.materials.len(),
        }
    }

    /// Keeps the user preset `preset` (its system preset and own keys)
    /// with everything read after `from`, under the name each has for the
    /// file's slicer and with the values it was read with; none: it is no
    /// user preset.
    pub(crate) fn set_user_preset(
        &mut self,
        from: ReadCount,
        preset: Option<&user_preset::UserPreset>,
    ) {
        let Some(dialect) = self.dialect else {
            return;
        };
        let entry = |names: Option<&Value>,
                     values: BTreeMap<String, Value>,
                     slicer: &BTreeMap<String, BTreeMap<String, String>>|
         -> user_preset::UserPresets {
            let name = names
                .and_then(|names| dialect_value(names, dialect))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty());
            let (Some(preset), Some(name)) = (preset, name) else {
                return BTreeMap::new();
            };
            // PrusaSlicer's project names the parent alone and finds what
            // differs itself.
            let kept = if dialect.bambu_family() {
                user_preset::UserPreset {
                    values,
                    slicer: slicer.get(dialect.id()).cloned().unwrap_or_default(),
                    ..preset.clone()
                }
            } else {
                user_preset::UserPreset {
                    inherits: preset.inherits.clone(),
                    ..user_preset::UserPreset::default()
                }
            };
            BTreeMap::from([(
                dialect.id().to_owned(),
                BTreeMap::from([(name.to_owned(), kept)]),
            )])
        };
        for (profiles, start) in [
            (&mut self.printers, from.printers),
            (&mut self.processes, from.processes),
        ] {
            for profile in &mut profiles[start..] {
                let id_key = profile_id_key(profile.kind);
                // A file that leaves its preset's id out is of its name.
                if preset.is_some()
                    && profile
                        .values
                        .get(id_key)
                        .and_then(|names| dialect_value(names, dialect))
                        .is_none()
                {
                    let id = json!({ dialect.id(): profile.name });
                    profile.values.insert(id_key.to_owned(), id);
                }
                profile.user_presets = entry(
                    profile.values.get(id_key),
                    profile.values.clone(),
                    &profile.slicer,
                );
            }
        }
        for (material, look) in &mut self.materials[from.materials..] {
            // The values its filament prints with: the density is the
            // material's, the colour its appearance's.
            let mut values = material.filament.clone();
            values.insert("filament_density".to_owned(), json!(material.density));
            if let Some(look) = look {
                values.insert("filament_colour".to_owned(), json!(look.filament_colour()));
            }
            material.user_presets = entry(
                material.filament.get("filament_settings_id"),
                values,
                &material.slicer,
            );
        }
    }

    /// Merges the materials of one filament's presets into one with
    /// variants (mitcad#1054, [`filaments`]), with `keep` only those of the
    /// printers chosen; the purge table and the nozzle assignments follow
    /// their materials.
    pub fn merge_filaments(&mut self, keep: Option<&[filaments::PrinterChoice]>) {
        let materials = std::mem::take(&mut self.materials);
        let (merged, into) = filaments::merge_filaments(materials, keep);
        self.materials = merged;
        let mut purge: Vec<(usize, usize, f64)> = Vec::new();
        for (from, to, volume) in std::mem::take(&mut self.purge) {
            if let (Some(Some(a)), Some(Some(b))) = (into.get(from), into.get(to))
                && a != b
                && !purge.iter().any(|(x, y, _)| x == a && y == b)
            {
                purge.push((*a, *b, volume));
            }
        }
        self.purge = purge;
        let mut differ = false;
        for plate in &mut self.nozzles {
            let mut filaments: Vec<(usize, u32, u32)> = Vec::new();
            for (from, nozzle, volume) in std::mem::take(&mut plate.filaments) {
                let Some(Some(material)) = into.get(from) else {
                    continue;
                };
                match filaments.iter().find(|(m, ..)| m == material) {
                    Some((_, n, v)) => differ |= (*n, *v) != (nozzle, volume),
                    None => filaments.push((*material, nozzle, volume)),
                }
            }
            plate.filaments = filaments;
        }
        self.nozzles.retain(|plate| !plate.filaments.is_empty());
        if differ {
            self.report.left_out.push(
                "the second nozzle of a filament the project has twice (one material here, it \
                 keeps the first one's nozzle)"
                    .to_owned(),
            );
        }
    }
}

/// The slicers' keys of the purge table (mitcad#705): read into the
/// design's overrides, written from its table, never kept as text.
pub(crate) const PURGE_KEYS: &[&str] = &[
    "flush_volumes_matrix",
    "flush_volumes_vector",
    "wiping_volumes_matrix",
    "wiping_volumes_extruders",
    "wiping_volumes_use_custom_matrix",
];

/// The numbers of a table's entries (texts), when every entry is one.
pub(crate) fn table_numbers<'a>(entries: impl Iterator<Item = &'a str>) -> Option<Vec<f64>> {
    entries.map(|e| print_keys::parse_number(e).ok()).collect()
}

/// What an import did with the file's keys.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportReport {
    /// The slicer's keys read into Mitcad's values.
    pub mapped: BTreeSet<String>,
    /// The slicer's keys kept as its own text.
    pub kept: BTreeSet<String>,
    /// What was left out and why (per-object settings, plates, formulas).
    pub left_out: Vec<String>,
    /// Values that could not be read.
    pub problems: Vec<String>,
    /// Each filament read, in the order of [`Imported::materials`]: the
    /// preset, the chain it inherits from and the colour its appearance
    /// has (mitcad#1053).
    pub filaments: Vec<FilamentNote>,
}

impl ImportReport {
    pub fn to_json(&self) -> Value {
        let log: Vec<String> = self.filaments.iter().map(FilamentNote::line).collect();
        json!({
            "mapped": self.mapped.len(),
            "mapped_keys": self.mapped,
            "kept": self.kept.len(),
            "kept_keys": self.kept,
            "left_out": self.left_out,
            "problems": self.problems,
            "log": log,
        })
    }
}

/// A filament an import read (mitcad#1053): its preset's name, the presets
/// it inherits from (the nearest first) and a base not found, and the
/// colour found for it (`#RRGGBB`, or `#RRGGBBAA` as the file gives it,
/// mitcad#6675; None: the neutral appearance).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FilamentNote {
    pub preset: String,
    pub inherits: Vec<String>,
    pub missing: Option<String>,
    pub colour: Option<String>,
}

impl FilamentNote {
    /// The log line: `Slicer import: <preset> inherits <chain>, color
    /// <hex|none>`.
    pub fn line(&self) -> String {
        format!(
            "Slicer import: {} inherits {}, color {}",
            self.preset,
            installed::chain_text(&self.inherits, self.missing.as_deref()),
            self.colour.as_deref().unwrap_or("none")
        )
    }
}

/// Reads a slicer's settings file: a 3MF project, a Bambu-family preset or
/// bundle, a PrusaSlicer configuration or bundle. `name` (the file's name)
/// tells the kind where the content does not; `dialect` names the Bambu
/// family's member when the file does not say.
pub fn read_file(name: &str, data: &[u8], dialect: Option<Dialect>) -> Result<Imported, String> {
    let lower = name.to_ascii_lowercase();
    if data.starts_with(b"PK") {
        let package = mitcad_3mf::read_package(data).map_err(|e| e.to_string())?;
        if package.file(bambu::PROJECT_FILE).is_some() {
            return bambu::read_project(&package, dialect);
        }
        if package.file(prusa::PROJECT_FILE).is_some() {
            return prusa::read_project(&package);
        }
        if package
            .files
            .iter()
            .any(|(p, _)| p.starts_with("Cura/") && p.ends_with(".global.cfg"))
        {
            return cura::read_project(&package);
        }
        if package
            .files
            .iter()
            .any(|(p, _)| p.to_ascii_lowercase().ends_with(".json"))
            && !package
                .files
                .iter()
                .any(|(p, _)| p.eq_ignore_ascii_case("[Content_Types].xml"))
        {
            return bambu::read_bundle(&package, dialect);
        }
        return Err(format!(
            "{name} has no print settings of a slicer Mitcad reads (Bambu Studio, OrcaSlicer, \
             QIDI Studio, PrusaSlicer, UltiMaker Cura)"
        ));
    }
    let text = std::str::from_utf8(data).map_err(|_| format!("{name} is not text"))?;
    if lower.ends_with(".json") || text.trim_start().starts_with('{') {
        return bambu::read_preset(text, dialect);
    }
    if lower.ends_with(".ini") || lower.ends_with(".config") || text.contains(" = ") {
        return prusa::read_config(name, text);
    }
    Err(format!(
        "{name} is no slicer's settings file Mitcad reads (a 3MF project, a preset .json or \
         bundle, a PrusaSlicer .ini)"
    ))
}

/// Which layers a settings file holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Layers {
    pub printer: bool,
    pub process: bool,
    pub filament: bool,
}

impl Layers {
    pub const ALL: Layers = Layers {
        printer: true,
        process: true,
        filament: true,
    };

    pub fn only(set: PrintSet) -> Layers {
        Layers {
            printer: set == PrintSet::Printer,
            process: set == PrintSet::Process,
            filament: set == PrintSet::Filament,
        }
    }

    /// The one layer it holds, if it holds one.
    fn single(self) -> Option<PrintSet> {
        match (self.printer, self.process, self.filament) {
            (true, false, false) => Some(PrintSet::Printer),
            (false, true, false) => Some(PrintSet::Process),
            (false, false, true) => Some(PrintSet::Filament),
            _ => None,
        }
    }
}

/// Reads a flat settings file (every layer's keys together, per-filament
/// values as lists): a printer and a process profile (`names`: their
/// presets' names, when the file gives them) and a material per filament,
/// as `layers` says; keys the map does not have are kept as the slicer's
/// text in the layer their name says (a file of one layer: in that one; a
/// project's one text of its filaments, [`source::PROJECT_SCALARS`]: the
/// process's).
pub(crate) fn read_flat(
    dialect: Dialect,
    source: &dyn source::Source,
    filaments: usize,
    layers: Layers,
    names: (Option<String>, Option<String>),
    out: &mut Imported,
) {
    let mapped = source::mapped_keys(dialect);
    let filaments = filaments.max(1);
    let mut printer_kept = BTreeMap::new();
    let mut process_kept = BTreeMap::new();
    let mut filament_kept: Vec<BTreeMap<String, String>> = vec![BTreeMap::new(); filaments];
    for key in source.keys() {
        if source::is_bookkeeping(&key) {
            continue;
        }
        // The purge table: the reader's own (mitcad#705).
        if mapped.contains(key.as_str()) || PURGE_KEYS.contains(&key.as_str()) {
            out.report.mapped.insert(key);
            continue;
        }
        let Some(raw) = source.raw(&key) else {
            continue;
        };
        // The project's one text (mitcad#6656): the process's, never a copy
        // per filament. A list of one text throughout (an older export's)
        // is that text; one of several says no one choice.
        if layers == Layers::ALL && source::project_scalar(dialect, &key) {
            let mut texts = source::distinct_texts(&source::kept_value(&raw));
            if texts.len() > 1 {
                out.report.left_out.push(
                    "how the filaments are mapped to the extruders (the project gives several \
                     modes, and it has one)"
                        .to_owned(),
                );
            } else if let Some(text) = texts.pop() {
                process_kept.insert(key.clone(), text);
                out.report.kept.insert(key);
            }
            continue;
        }
        let set = layers
            .single()
            .unwrap_or_else(|| source::leftover_set(&key));
        // Preset metadata a project carries in its own form, kept in that
        // form (mitcad#2008: a preset's `filament_id` as `filament_ids`).
        let stored = if dialect.bambu_family() {
            source::project_key(&key).to_owned()
        } else {
            key.clone()
        };
        match set {
            PrintSet::Filament if layers.filament => {
                let per_filament = filaments > 1 && source.count(&key) == Some(filaments);
                for (i, kept) in filament_kept.iter_mut().enumerate() {
                    let text = if per_filament {
                        source.text(&key, true, i).unwrap_or_default()
                    } else {
                        raw.clone()
                    };
                    kept.insert(stored.clone(), text);
                }
            }
            PrintSet::Printer if layers.printer => {
                printer_kept.insert(stored.clone(), raw);
            }
            PrintSet::Process if layers.process => {
                process_kept.insert(stored.clone(), raw);
            }
            _ => continue,
        }
        out.report.kept.insert(stored);
    }
    let mut problems = Vec::new();
    if layers.printer {
        let values = source::read_layer(dialect, PrintSet::Printer, source, 0, &mut problems);
        out.printers.push(profile_from(
            dialect,
            ProfileKind::Printer,
            values,
            printer_kept,
            names.0.clone(),
            "Imported printer",
        ));
    }
    if layers.process {
        let values = source::read_layer(dialect, PrintSet::Process, source, 0, &mut problems);
        out.processes.push(profile_from(
            dialect,
            ProfileKind::Process,
            values,
            process_kept,
            names.1.clone(),
            "Imported process",
        ));
    }
    if layers.filament {
        for (i, kept) in filament_kept.into_iter().enumerate() {
            let values = source::read_layer(dialect, PrintSet::Filament, source, i, &mut problems);
            let taken: Vec<String> = out.materials.iter().map(|(m, _)| m.id.clone()).collect();
            let (material, appearance, colour) =
                material_from_filament(dialect, values, kept, i, &|id| {
                    taken.iter().any(|t| t == id)
                });
            // The chain is the caller's to fill in (a preset's).
            out.report.filaments.push(FilamentNote {
                preset: material.name.clone(),
                colour,
                ..FilamentNote::default()
            });
            out.materials.push((material, Some(appearance)));
        }
    }
    out.report.problems.extend(problems);
}

/// Text for XML attributes and elements.
pub(crate) fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// A filament's values read from a slicer as a material: named after its
/// preset (or its type), its density the filament's (else the built-in of
/// its type's), its colour as a plastic appearance, the rest as its
/// filament values and the slicer's own keys. Every filament gets an
/// appearance (mitcad#1053): its `filament_colour`, else the Bambu
/// family's `default_filament_colour` (a preset of that family keeps no
/// `filament_colour`: the slicer takes it from the project), else the
/// neutral plastic ([`neutral_appearance`]). The material's colour is its
/// appearance's from then on: the material keeps no `filament_colour` of
/// its own, and the export writes the appearance's. A colour with an alpha
/// (`#RRGGBBAA`) keeps it as the appearance's opacity (mitcad#6675,
/// [`filament_appearance`]). Also the colour found, as given, if any.
pub(crate) fn material_from_filament(
    dialect: Dialect,
    mut values: BTreeMap<String, Value>,
    slicer: BTreeMap<String, String>,
    index: usize,
    taken: &dyn Fn(&str) -> bool,
) -> (Material, Appearance, Option<String>) {
    let preset = values
        .get("filament_settings_id")
        .and_then(|v| dialect_value(v, dialect))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned);
    let filament_type = values
        .get("filament_type")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let name = preset.clone().unwrap_or_else(|| match &filament_type {
        Some(t) => format!("{t} filament {}", index + 1),
        None => format!("Filament {}", index + 1),
    });
    let based_on = filament_type.as_deref().and_then(|t| {
        material::built_in()
            .iter()
            .find(|m| {
                m.filament
                    .get("filament_type")
                    .and_then(Value::as_str)
                    .is_some_and(|own| own.eq_ignore_ascii_case(t))
            })
            .map(|m| m.id.clone())
    });
    let density = values
        .remove("filament_density")
        .and_then(|v| v.as_f64())
        .filter(|d| *d > 0.0 && d.is_finite())
        .or_else(|| {
            based_on
                .as_deref()
                .and_then(material::built_in_material)
                .map(|m| m.density)
        })
        .unwrap_or(1.24);
    let id = free_id(&slug(&name), taken);
    let colour = values
        .get("filament_colour")
        .and_then(Value::as_str)
        .and_then(print_keys::color)
        .or_else(|| {
            slicer
                .get("default_filament_colour")
                .map(String::as_str)
                .and_then(first_colour)
        });
    let appearance = colour
        .as_deref()
        .and_then(|hex| filament_appearance(&id, &name, hex))
        .unwrap_or_else(|| neutral_appearance(&id, &name));
    // The filament's values a material keeps; its colour is its
    // appearance's.
    values.retain(|key, value| material::check_filament_value(key, value).is_ok());
    values.remove("filament_colour");
    let material = Material {
        sheet_process: None,
        id,
        name,
        density,
        appearance: Some(appearance.id.clone()),
        filament: values,
        slicer: if slicer.is_empty() {
            BTreeMap::new()
        } else {
            BTreeMap::from([(dialect.id().to_owned(), slicer)])
        },
        variants: Vec::new(),
        user_presets: Default::default(),
        appearances: Vec::new(),
        based_on,
        class: None,
        version: None,
        origin: None,
        properties: Default::default(),
        reference: None,
        machining: None,
    };
    (material, appearance, colour)
}

/// The first colour of a kept text: `#RRGGBB` or `#RRGGBBAA`, a JSON list
/// of them (`["#RRGGBB"]`) or a `;` list; None when it names none (`""`).
fn first_colour(text: &str) -> Option<String> {
    match source::kept_value(text) {
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .find_map(print_keys::color),
        _ => print_keys::split_list(text)
            .iter()
            .find_map(|t| print_keys::color(t.trim().trim_matches('"'))),
    }
}

/// Whether an appearance id is the own colour of a material, or of the
/// one it was made from (`based_on`: a copy keeps its source's default).
#[doc(hidden)]
pub fn is_own_colour(material: &Material, id: &str) -> bool {
    std::iter::once(&material.id)
        .chain(&material.based_on)
        .any(|owner| own_colour_id(owner) == id)
}

/// A material's own colour made again (mitcad#1242), under the id `id`
/// it names, for a library file or a design that lost it (a slicer import
/// or an older version wrote the item without it): as [`filament_appearance`]
/// makes it, in the material's filament colour: its own `filament_colour`
/// (a file from before mitcad#1055), else a slicer's
/// `default_filament_colour` it keeps, else the neutral grey
/// ([`NEUTRAL_FILAMENT_COLOR`]).
#[doc(hidden)]
pub fn own_colour_again(material: &Material, id: &str) -> Appearance {
    let look_of = |hex: &str| filament_appearance(&material.id, &material.name, hex);
    let mut look = material
        .filament
        .get("filament_colour")
        .and_then(Value::as_str)
        .and_then(look_of)
        .or_else(|| {
            material
                .slicer
                .values()
                .filter_map(|keys| keys.get("default_filament_colour"))
                .map(String::as_str)
                .find_map(first_colour)
                .and_then(|hex| look_of(&hex))
        })
        .unwrap_or_else(|| neutral_appearance(&material.id, &material.name));
    look.id = id.to_owned();
    look
}

/// The colour of a filament whose slicer files give it none (mitcad#1053):
/// a neutral light grey, `#BFBFBF`.
pub const NEUTRAL_FILAMENT_COLOR: [f64; 3] = [191.0 / 255.0; 3];

/// The printer preset a slicer's project names when the design has no
/// printer of its own (no profile chosen, no slicer preset kept): a
/// stand-in the slicer does not know.
pub(crate) const STAND_IN_PRINTER: &str = "Mitcad printer";

/// The export's warning when it names [`STAND_IN_PRINTER`] (mitcad#1727),
/// for agents: what to do, with the command.
pub const NO_PRINTER_PROFILE: &str = "no printer profile was imported: the project names a \
     stand-in printer, which the slicer cannot slice with until a real printer is chosen there; \
     import the printer's profile first (import_print_profile, or the Printer row of Send to \
     Slicer)";

/// [`NO_PRINTER_PROFILE`] in plain words, as the application shows it
/// (the result's `warning_messages`).
pub const NO_PRINTER_PROFILE_MESSAGE: &str = "no printer was chosen: the slicer gets a stand-in \
     printer and cannot slice until a real printer is chosen there; choose one in the Printer \
     row, or bring the printer's settings in with Import from Slicer…";

/// The appearance of an imported material whose filament has no colour
/// anywhere (mitcad#1053): the library's white plastic in the neutral grey
/// ([`NEUTRAL_FILAMENT_COLOR`]), named for the material (`<name> color`,
/// its id the material's, as [`plastic_appearance`]'s).
pub(crate) fn neutral_appearance(material: &str, name: &str) -> Appearance {
    plastic_appearance(material, name, NEUTRAL_FILAMENT_COLOR)
}

/// The key that names a kind of profile's preset in the slicers.
pub(crate) fn profile_id_key(kind: ProfileKind) -> &'static str {
    match kind {
        ProfileKind::Printer => "printer_settings_id",
        ProfileKind::Process => "print_settings_id",
    }
}

/// A profile from values read: named after its preset (`printer_settings_id`
/// or `print_settings_id` for the dialect), else `fallback`.
pub(crate) fn profile_from(
    dialect: Dialect,
    kind: ProfileKind,
    values: BTreeMap<String, Value>,
    slicer: BTreeMap<String, String>,
    name: Option<String>,
    fallback: &str,
) -> PrintProfile {
    let id_key = profile_id_key(kind);
    let name = name
        .filter(|n| !n.trim().is_empty())
        .or_else(|| {
            values
                .get(id_key)
                .and_then(|v| dialect_value(v, dialect))
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| fallback.to_owned());
    let mut profile = PrintProfile::new(&slug(&name), name.trim(), kind);
    profile.values = values;
    if !slicer.is_empty() {
        profile.slicer.insert(dialect.id().to_owned(), slicer);
    }
    profile.normalize();
    profile
}

/// The settings written for a slicer: the 3MF's application, its more
/// metadata and namespaces, more files, and each part's own metadata.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExportOutput {
    /// The slicer named as the 3MF's writer; none: MitCad's own name stays.
    pub application: Option<String>,
    pub metadata: Vec<(String, String)>,
    pub namespaces: Vec<(String, String)>,
    pub files: Vec<(String, Vec<u8>)>,
    pub part_metadata: Vec<Vec<(String, String)>>,
    /// The filament slot of each part (0 the first).
    pub slots: Vec<usize>,
    /// Each part's own values written (mitcad#1052): its material's
    /// filament values the slicer has keys for and the printer and process
    /// values it does not share with the other parts.
    pub own_values: Vec<usize>,
    pub warnings: Vec<String>,
    /// The warnings of `warnings` about slicer keys (mitcad#4397), with
    /// their keys as data.
    pub keyed_warnings: Vec<KeyedWarning>,
    /// The filament changes and pauses written (mitcad#1596).
    pub layer_events: Vec<WrittenEvent>,
    /// Geometry only or a print project (mitcad#2008).
    pub delivery: Delivery,
    /// The filament slot of each part's painted filaments
    /// ([`ExportPart::paints`], mitcad#4348), in their order; empty when
    /// the export paints none (geometry only, Cura).
    pub paint_slots: Vec<Vec<usize>>,
    /// The triangles' attribute of the slicer's painting (mitcad#4348):
    /// [`painting_attribute`] of the dialect when the export paints.
    pub paint_attribute: Option<&'static str>,
}

/// The triangles' attribute of a slicer's multi-filament painting
/// (mitcad#4348): the Bambu Studio family's `paint_color`, PrusaSlicer's
/// `slic3rpe:mmu_segmentation` (its MMU painting); Cura has none. Each
/// painted triangle's value is [`mitcad_3mf::paint::whole_triangle`] of
/// its filament slot (1 the first), beside the support painting
/// (mitcad#4406).
pub fn painting_attribute(dialect: Dialect) -> Option<&'static str> {
    match dialect {
        Dialect::BambuStudio | Dialect::OrcaSlicer | Dialect::QidiStudio => {
            Some(mitcad_3mf::paint::BAMBU_COLORS)
        }
        Dialect::PrusaSlicer => Some(mitcad_3mf::paint::PRUSA_COLORS),
        Dialect::Cura => None,
    }
}

/// Whether a dialect's filament colours keep an alpha (`#RRGGBBAA`,
/// mitcad#6675): the Bambu family's, whose translucent filaments have one.
/// The others get `#RRGGBB`.
pub(crate) fn keeps_alpha(dialect: Dialect) -> bool {
    match dialect {
        Dialect::BambuStudio | Dialect::OrcaSlicer | Dialect::QidiStudio => true,
        Dialect::PrusaSlicer | Dialect::Cura => false,
    }
}

/// The export's warning when a face colour's filament slot is past the
/// last one a slicer paints ([`mitcad_3mf::paint::MAX_STATE`],
/// mitcad#4348): those faces print in the body's own filament.
pub const PAINTED_BEYOND_STATES: &str = "some faces in colors of their own need more \
     filaments than the slicer paints with, so they print in the body's own filament: use fewer \
     colors or fewer materials";

/// The export's warning when a body's faces coloured on their own go out
/// as geometry only (mitcad#4348): no filament is sent, so they print in
/// the slicer's one filament.
pub const PAINTED_GEOMETRY_ONLY: &str = "the faces in colors of their own are sent as \
     colors of the geometry only and print in one filament: choose a material for the body to \
     send a print project that prints each color with a filament of its own";

/// A warning of a slicer's export about the slicer's keys (mitcad#4397,
/// `docs/ui-conventions.md` "What a text says"): `text` is the warning as
/// the export's `warnings` give it to agents, which names the keys;
/// `message` says the same in plain words without them, and `keys` are
/// the keys it is about, which the application shows by their plain names
/// and counts where they have none, never as raw keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyedWarning {
    pub text: String,
    pub message: String,
    pub keys: Vec<String>,
}

/// At most this many keys are named in a [`KeyedWarning`]'s `text`; the
/// rest are counted (its `keys` has them all).
const NAMED_KEYS: usize = 8;

impl KeyedWarning {
    /// A warning about `keys`, its text for agents the keys (the first
    /// [`NAMED_KEYS`], then how many more) before the message.
    pub(crate) fn new(keys: Vec<String>, message: String) -> Self {
        let mut named = keys
            .iter()
            .take(NAMED_KEYS)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ");
        if keys.len() > NAMED_KEYS {
            named.push_str(&format!(" and {} more", keys.len() - NAMED_KEYS));
        }
        Self {
            text: format!("{named}: {message}"),
            message,
            keys,
        }
    }
}

/// A part of an export: its name, settings, number of triangles and of
/// placements.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportPart<'a> {
    pub name: &'a str,
    pub settings: &'a EffectivePrint,
    pub triangles: usize,
    pub placements: usize,
    /// The filaments of its faces coloured on their own (mitcad#4348):
    /// its settings in each colour of such faces (that colour its
    /// `filament_colour`), with the face's own filament material in place
    /// of the part's where the face has one (mitcad#5758: one entry per
    /// colour and material), in the order of the triangles' first use;
    /// empty for a part without them. The dialects that paint
    /// ([`painting_attribute`]) give each a filament slot, shared with any
    /// slot of the same material in the same colour.
    pub paints: &'a [EffectivePrint],
}

/// An object of an export's build (mitcad#856): its name and its parts
/// (indices into the export's parts).
#[derive(Debug, Clone, PartialEq)]
pub struct ExportObject<'a> {
    pub name: &'a str,
    pub parts: Vec<usize>,
}

/// What every export shares: the slots and the values all parts share.
pub(crate) struct Shared<'a> {
    pub dialect: Dialect,
    pub parts: &'a [ExportPart<'a>],
    /// Each part's slot.
    pub slots: Vec<usize>,
    /// Each slot's settings: its first part's, or for a slot that only a
    /// filament change prints with (mitcad#1596), that filament's.
    pub slot_settings: Vec<&'a EffectivePrint>,
    /// Printer and process values every part has alike.
    pub values: BTreeMap<String, Value>,
    /// Each part's values that are not shared.
    pub overrides: Vec<BTreeMap<String, Value>>,
    /// The purge table of the slots (mitcad#705).
    pub purge: print_purge::Matrix,
    /// The printer's extruders as the slicer's own preset of it has them
    /// (mitcad#2207), when the document found it.
    pub extruders: Option<usize>,
    /// The values of [`PRESET_PRINTER_KEYS`] in the slicer's own preset of
    /// the printer (mitcad#5785), those the document found.
    pub preset_values: BTreeMap<String, Value>,
    /// Whether the document found the slicer's own preset of the printer
    /// when it looked for [`PRESET_PRINTER_KEYS`] ([`SlicerPrinter::preset_found`],
    /// mitcad#6448).
    pub preset_found: bool,
    /// Whether the export writes filament changes at print heights that
    /// change to filaments of their own slots (mitcad#1596: the Bambu
    /// family's manual changes).
    pub layer_changes: bool,
    /// Each part's slots of its painted filaments (mitcad#4348,
    /// [`ExportPart::paints`]), in their order.
    pub paint_slots: Vec<Vec<usize>>,
}

impl<'a> Shared<'a> {
    /// The slots of the parts, then a slot for each filament of `extra`
    /// (those the layer events change to, mitcad#1596) that no part prints
    /// with.
    fn new(
        dialect: Dialect,
        parts: &'a [ExportPart<'a>],
        purge: &[PurgeOverride],
        extra: &[&'a EffectivePrint],
    ) -> Self {
        // A slot per material and appearance (mitcad#1055): two colours of
        // one material are two filaments of the same values.
        let mut filaments: Vec<(&str, Option<&str>)> = Vec::new();
        let mut slot_settings: Vec<&'a EffectivePrint> = Vec::new();
        let slots = parts
            .iter()
            .map(|p| {
                let filament = (
                    p.settings.material.as_str(),
                    p.settings.appearance.as_deref(),
                );
                match filaments.iter().position(|f| *f == filament) {
                    Some(slot) => slot,
                    None => {
                        filaments.push(filament);
                        slot_settings.push(p.settings);
                        filaments.len() - 1
                    }
                }
            })
            .collect();
        // The painted filaments of faces coloured on their own
        // (mitcad#4348), for the dialects that paint: the slot of the same
        // material in the same colour (a split's piece of it, another
        // body's painted face), else one of their own after the parts'.
        let paints = painting_attribute(dialect).is_some();
        let colour = |s: &EffectivePrint| s.filament.get("filament_colour").map(|(v, _)| v.clone());
        let paint_slots = parts
            .iter()
            .map(|p| {
                if !paints {
                    return Vec::new();
                }
                p.paints
                    .iter()
                    .map(|settings| {
                        let same = slot_settings.iter().position(|s| {
                            s.material == settings.material && colour(s) == colour(settings)
                        });
                        match same {
                            Some(slot) => slot,
                            None => {
                                filaments.push((
                                    settings.material.as_str(),
                                    settings.appearance.as_deref(),
                                ));
                                slot_settings.push(settings);
                                slot_settings.len() - 1
                            }
                        }
                    })
                    .collect()
            })
            .collect();
        for &settings in extra {
            let filament = (settings.material.as_str(), settings.appearance.as_deref());
            if !filaments.contains(&filament) {
                filaments.push(filament);
                slot_settings.push(settings);
            }
        }
        let mut values = BTreeMap::new();
        if let Some(first) = parts.first() {
            for (key, (value, _)) in &first.settings.values {
                if parts[1..]
                    .iter()
                    .all(|p| p.settings.values.get(key).is_some_and(|(v, _)| v == value))
                {
                    values.insert(key.clone(), value.clone());
                }
            }
        }
        let overrides = parts
            .iter()
            .map(|p| {
                p.settings
                    .values
                    .iter()
                    .filter(|(key, _)| !values.contains_key(*key))
                    .map(|(key, (value, _))| (key.clone(), value.clone()))
                    .collect()
            })
            .collect();
        let purge = purge_matrix(&slot_settings, purge);
        Shared {
            dialect,
            parts,
            slots,
            slot_settings,
            values,
            overrides,
            purge,
            extruders: None,
            preset_values: BTreeMap::new(),
            preset_found: false,
            layer_changes: !extra.is_empty(),
            paint_slots,
        }
    }

    /// The slots a part prints with: its own and its painted filaments'
    /// (mitcad#4348).
    pub(crate) fn part_slots(&self, part: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(self.slots[part])
            .chain(self.paint_slots.get(part).into_iter().flatten().copied())
    }

    /// The slot of a filament (its material and appearance), when it has
    /// one.
    pub(crate) fn slot_of(&self, settings: &EffectivePrint) -> Option<usize> {
        self.slot_settings
            .iter()
            .position(|s| s.material == settings.material && s.appearance == settings.appearance)
    }

    /// The settings of the design's printer: the first part's.
    fn first(&self) -> Option<&EffectivePrint> {
        self.parts.first().map(|p| p.settings)
    }

    /// The warning about the slicer's own keys that the project does not
    /// carry for every part (mitcad#7722): those of the parts' profiles
    /// and levels, compared part by part (a material's are its slot's). The
    /// project gets the first part's; a key that another part keeps with
    /// another text, or that the first part has not, is in the warning. A
    /// part without a key loses nothing. MitCad does not know whether the
    /// slicer reads such a key from an object, a part or the project, and a
    /// slicer drops one in the wrong place without a message, so none is
    /// written on an object or a part.
    fn kept_keys_differ(&self) -> Option<KeyedWarning> {
        let (first, others) = self.parts.split_first()?;
        let first = own_kept(first.settings, self.dialect);
        let mut differ: BTreeSet<&str> = BTreeSet::new();
        for part in others {
            for (key, text) in own_kept(part.settings, self.dialect) {
                let written = first.get(key);
                // Without the first part's, the project's one text of its
                // filaments is another part's, or left out with a warning
                // of its own (`bambu::project_scalars`).
                let scalar = written.is_none() && source::project_scalar(self.dialect, key);
                if written != Some(&text) && !scalar {
                    differ.insert(key);
                }
            }
        }
        (!differ.is_empty()).then(|| {
            KeyedWarning::new(
                differ.into_iter().map(str::to_owned).collect(),
                "the bodies' print settings keep different values that MitCad has no setting \
                 for, and the project gets one of each for all its bodies: the first body's, or \
                 the slicer's own where the first body has none; send the bodies on separate \
                 plates with a file per plate, or set the others in the slicer"
                    .to_owned(),
            )
        })
    }

    /// A slot's filament values.
    fn filament(&self, slot: usize) -> &BTreeMap<String, (Value, crate::document::PrintFrom)> {
        &self.slot_settings[slot].filament
    }

    /// The printer's filament slots, when it says.
    fn printer_slots(&self) -> Option<i64> {
        match self.first()?.value("filament_slots") {
            Some(print_keys::Value::Integer(n)) => Some(n),
            _ => None,
        }
    }
}

/// The slicer's own keys that settings keep from their profiles and levels,
/// not from the material, with their texts: settings only, no bookkeeping
/// of a preset and not the printers and processes it is for.
fn own_kept(settings: &EffectivePrint, dialect: Dialect) -> BTreeMap<&str, &str> {
    settings
        .slicer
        .get(dialect.id())
        .into_iter()
        .flatten()
        .filter(|(key, (_, from))| {
            !matches!(from, crate::document::PrintFrom::Material(_))
                && user_preset::is_setting(key)
                && !source::PRESET_APPLICABILITY.contains(&key.as_str())
        })
        .map(|(key, (text, _))| (key.as_str(), text.as_str()))
        .collect()
}

/// A Mitcad value as the dialect's keys and texts: none when the dialect
/// has no counterpart, or the value does not convert (a warning).
pub(crate) fn dialect_texts(
    dialect: Dialect,
    def: &'static KeyDef,
    value: &Value,
    context: &BTreeMap<String, Value>,
    warnings: &mut Vec<String>,
) -> Vec<(&'static str, String)> {
    let Some(dk) = def.dialect(dialect) else {
        return Vec::new();
    };
    if def.per_dialect {
        return dialect_value(value, dialect)
            .and_then(Value::as_str)
            .map(|text| vec![(dk.key, text.to_owned())])
            .unwrap_or_default();
    }
    let parsed = match value_of(def, value) {
        Ok(parsed) => parsed,
        Err(e) => {
            warnings.push(format!("{}: {e}", def.key));
            return Vec::new();
        }
    };
    let lookup = |key: &str| -> Option<print_keys::Value> {
        let other = print_keys::key(key)?;
        value_of(other, context.get(key)?).ok()
    };
    match print_keys::write(def, dialect, &parsed, &lookup) {
        Ok(pairs) => pairs,
        Err(e) => {
            warnings.push(format!("{} for {dialect}: {e}", def.key));
            Vec::new()
        }
    }
}

/// The purge table of filament slots, each the settings of its first
/// part (in slot order): the materials' values, the first slot's
/// multiplier (the design's printer and process are the first part's) and
/// `overrides`.
pub fn purge_matrix(slots: &[&EffectivePrint], overrides: &[PurgeOverride]) -> print_purge::Matrix {
    let values: Vec<(&str, print_purge::PurgeValues)> = slots
        .iter()
        .map(|settings| {
            let values = print_purge::filament_values(|k| settings.filament.get(k).map(|(v, _)| v));
            (settings.material.as_str(), values)
        })
        .collect();
    let multiplier = print_purge::multiplier_of(
        slots
            .first()
            .and_then(|s| s.values.get(print_purge::MULTIPLIER))
            .map(|(v, _)| v),
    );
    print_purge::Matrix::new(&values, multiplier, overrides)
}

/// A print plate of an export (mitcad#1050): its name, its objects
/// (indices into the export's objects; with none, 0 stands for the one
/// object of every part) and its own values (process keys by Mitcad key).
#[derive(Debug, Clone, PartialEq)]
pub struct ExportPlate<'a> {
    pub name: &'a str,
    pub objects: Vec<usize>,
    pub values: &'a BTreeMap<String, Value>,
    /// The nozzles its filaments are assigned to (mitcad#6676), which only
    /// Bambu Studio's project keeps.
    pub nozzles: &'a [NozzleAssignment],
    /// The one build of an export without plates, which gets a plate only
    /// to carry `nozzles` (mitcad#6676): when none of them is a written
    /// filament's the file has no plate, as without them, and its parts
    /// keep their own values either way.
    pub build: bool,
}

/// The export's warning when a slicer whose project keeps no nozzle per
/// filament and plate gets a design that assigns them (mitcad#6676).
pub const NOZZLES_LEFT_OUT: &str = "the nozzle assignments are not sent: only a Bambu Studio \
     project keeps the nozzles chosen for a plate's filaments";

/// The export's warning when the bodies sent without the design's plates
/// lie on plates whose nozzle assignments differ (mitcad#6676).
pub const NOZZLES_DIFFER: &str = "the nozzle assignments are not sent: the bodies are on plates \
     that assign nozzles differently; send the plates, or one plate at a time, to keep them";

/// Writes the parts' settings for a slicer, with the design's purge
/// volumes set by hand (mitcad#705), by the build's `objects` (mitcad#856;
/// none: one object named `model_name` of every part).
pub fn export(
    dialect: Dialect,
    model_name: &str,
    parts: &[ExportPart<'_>],
    objects: &[ExportObject<'_>],
    purge: &[PurgeOverride],
) -> ExportOutput {
    export_plates(dialect, model_name, parts, objects, purge, &[])
}

/// [`export`] of a file of print plates (mitcad#1050; none: no plates of
/// the design's): the Bambu family gets a `<plate>` block per plate with
/// its objects and the plate settings it keeps per plate
/// ([`crate::print_plates::BAMBU_PLATE_KEYS`], never an object's
/// override); PrusaSlicer reads its beds from where the objects lie and
/// keeps those keys for the whole project, so an object's value of one is
/// left out with a warning; Cura has one plate.
pub fn export_plates(
    dialect: Dialect,
    model_name: &str,
    parts: &[ExportPart<'_>],
    objects: &[ExportObject<'_>],
    purge: &[PurgeOverride],
    plates: &[ExportPlate<'_>],
) -> ExportOutput {
    export_print(
        dialect,
        model_name,
        parts,
        objects,
        purge,
        plates,
        &ChangeExport::default(),
        &SlicerPrinter::default(),
    )
}

/// What an export takes from the receiving slicer's own preset of the
/// design's printer, when the document finds that preset among the
/// installed slicers' (`installed::printer_extruders`,
/// `installed::printer_preset_values`): its extruders (mitcad#2207) and
/// its values of [`PRESET_PRINTER_KEYS`] (mitcad#5785).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SlicerPrinter {
    pub extruders: Option<usize>,
    pub values: BTreeMap<String, Value>,
    /// Whether the preset was found when the document looked for the
    /// design's missing [`PRESET_PRINTER_KEYS`] in it, also when it has
    /// none of them (mitcad#6448: a slicer version whose presets no longer
    /// have the key).
    pub preset_found: bool,
}

/// Printer keys a Bambu Studio project takes from the slicer's own preset
/// of the printer when the design's printer does not keep them
/// (mitcad#5785). The file's keys are laid over the slicer's built-in
/// defaults; a key the project leaves out is the printer preset's only
/// where the loader fills it from the installed preset.
///
/// `nozzle_type`: Bambu Studio up to 02.08.03 reads it, a printer setting
/// its presets have; left out and not filled, it is the default,
/// undefined, a nozzle of hardness 0, below a filament's
/// `required_nozzle_HRC`. From 02.08.04.57 on it is an obsolete key the
/// loader drops (`PrintConfigDef::handle_legacy`), and the presets do not
/// have it (by the slicer's published source, mitcad#6448). It stays
/// written when the design's printer or the preset has it. A printer
/// imported from a preset without the key keeps none.
pub const PRESET_PRINTER_KEYS: &[&str] = &["nozzle_type"];

/// [`export_plates`] with the filament changes and pauses at print heights
/// of its plates (mitcad#1596, `layer_events.rs`): the Bambu family gets a
/// filament slot for each filament changed to that no part prints with,
/// and its prime tower off when every plate's parts print with one
/// filament (`bambu.rs`, `manual_changes_only`). `printer`: what the
/// slicer's own preset of the printer has ([`SlicerPrinter`]): its
/// extruders (mitcad#2207), which the Bambu family's purge table and
/// multiplier follow when the design's printer lists fewer nozzles, and
/// the values of [`PRESET_PRINTER_KEYS`] a Bambu Studio project gets when
/// the design's printer has none (mitcad#5785).
#[allow(clippy::too_many_arguments)]
pub fn export_print(
    dialect: Dialect,
    model_name: &str,
    parts: &[ExportPart<'_>],
    objects: &[ExportObject<'_>],
    purge: &[PurgeOverride],
    plates: &[ExportPlate<'_>],
    changes: &ChangeExport,
    printer: &SlicerPrinter,
) -> ExportOutput {
    let extra: Vec<&EffectivePrint> = match dialect {
        Dialect::BambuStudio | Dialect::OrcaSlicer | Dialect::QidiStudio => {
            changes.filaments.iter().collect()
        }
        Dialect::PrusaSlicer | Dialect::Cura => Vec::new(),
    };
    // Nothing chosen: the geometry alone, the receiver's own printer,
    // process and filaments (mitcad#2008, `delivery.rs`).
    let events: usize = changes.plates.iter().map(|p| p.events.len()).sum();
    let delivery = delivery_of(parts, changes.filaments.len() + events);
    // The build's plate carries nozzles for Bambu Studio's filaments alone
    // (mitcad#6676).
    let plates = if plates.iter().any(|p| p.build)
        && (delivery == Delivery::Geometry || dialect != Dialect::BambuStudio)
    {
        &plates[..0]
    } else {
        plates
    };
    if delivery == Delivery::Geometry {
        let mut shared = Shared::new(dialect, parts, purge, &[]);
        // Every part in slot 1: no filament is sent, and no face painted
        // (mitcad#4348).
        shared.slots = vec![0; parts.len()];
        shared.slot_settings.truncate(1);
        shared.paint_slots = vec![Vec::new(); parts.len()];
        let mut out = match dialect {
            Dialect::BambuStudio | Dialect::OrcaSlicer | Dialect::QidiStudio => {
                delivery::bambu_geometry(&shared, model_name, objects, plates)
            }
            Dialect::PrusaSlicer => delivery::prusa_geometry(&shared),
            Dialect::Cura => cura::export(&shared),
        };
        out.delivery = Delivery::Geometry;
        out.slots = shared.slots.clone();
        out.own_values = vec![0; parts.len()];
        out.paint_slots = shared.paint_slots.clone();
        // A material makes faces coloured on their own a print project's
        // painting (mitcad#4348).
        if painting_attribute(dialect).is_some() && parts.iter().any(|p| !p.paints.is_empty()) {
            out.warnings.push(PAINTED_GEOMETRY_ONLY.to_owned());
        }
        return out;
    }
    let mut shared = Shared::new(dialect, parts, purge, &extra);
    shared.extruders = printer.extruders;
    shared.preset_values.clone_from(&printer.values);
    shared.preset_found = printer.preset_found;
    let mut out = match dialect {
        Dialect::BambuStudio | Dialect::OrcaSlicer | Dialect::QidiStudio => {
            bambu::export(&shared, model_name, objects, plates)
        }
        Dialect::PrusaSlicer => prusa::export(&shared, !plates.is_empty()),
        Dialect::Cura => cura::export(&shared),
    };
    // What Cura's export leaves out of the settings chosen (mitcad#2008).
    if dialect == Dialect::Cura {
        let settings: Vec<&EffectivePrint> = parts.iter().map(|p| p.settings).collect();
        out.warnings
            .extend(readiness(dialect, &settings, false).left_out);
    }
    let filaments = shared.slot_settings.len();
    if let Some(slots) = shared.printer_slots()
        && filaments as i64 > slots
    {
        out.warnings.push(format!(
            "the parts print with {filaments} filaments (materials and appearances), and the \
             printer has {slots} filament slots"
        ));
    }
    out.slots = shared.slots.clone();
    out.own_values = (0..parts.len())
        .map(|i| {
            let filament = shared.filament(shared.slots[i]);
            let written = filament
                .keys()
                .filter(|k| print_keys::key(k).is_some_and(|d| d.dialect(dialect).is_some()))
                .count();
            written + shared.overrides[i].len()
        })
        .collect();
    layer_events::write(&shared, changes, &mut out);
    out.delivery = Delivery::Project;
    // The painted faces' slots (mitcad#4348).
    out.paint_slots = shared.paint_slots.clone();
    if shared.paint_slots.iter().any(|s| !s.is_empty()) {
        out.paint_attribute = painting_attribute(dialect);
    }
    out
}

/// A filament key's entries per slot for the Bambu family's and
/// PrusaSlicer's lists: an override of the printer's extruder settings
/// that some slots set takes `nil` in the others (the printer's value
/// there), so that the list is whole and is written. The answer says which
/// slots set the key themselves.
pub(crate) fn fill_overrides(def: &KeyDef, entries: &mut [Option<String>]) -> Vec<bool> {
    let set: Vec<bool> = entries.iter().map(Option::is_some).collect();
    if def.overrides_printer() && set.contains(&true) {
        for entry in entries.iter_mut() {
            entry.get_or_insert_with(|| "nil".to_owned());
        }
    }
    set
}

/// A slot's filament values, by Mitcad key, with where each comes from.
pub(crate) type FilamentValues = BTreeMap<String, (Value, crate::document::PrintFrom)>;

/// The filament keys an export fills itself when a slot's material does
/// not set them (the type `PLA`, the colour white, the material's name as
/// the preset's), never from another slot.
const OWN_FALLBACKS: [&str; 3] = ["filament_type", "filament_colour", "filament_settings_id"];

/// MitCad's generic filaments (the base library's `materials/*.json`,
/// tools/libraries/print-library, MitCad's own starting points): by
/// filament type, the values a slot of that type takes where its material
/// sets none of its own and another slot does (mitcad#1052).
const GENERIC_FILAMENTS: [(&str, [f64; 6]); 6] = [
    ("PLA", [1.75, 210.0, 215.0, 60.0, 60.0, 100.0]),
    ("PETG", [1.75, 240.0, 240.0, 75.0, 75.0, 50.0]),
    ("ABS", [1.75, 250.0, 250.0, 100.0, 100.0, 20.0]),
    ("ASA", [1.75, 255.0, 255.0, 100.0, 100.0, 20.0]),
    ("TPU", [1.75, 225.0, 225.0, 40.0, 40.0, 100.0]),
    ("PA", [1.75, 265.0, 265.0, 90.0, 90.0, 0.0]),
];

/// The keys of [`GENERIC_FILAMENTS`]' values, in their order.
const GENERIC_KEYS: [&str; 6] = [
    "filament_diameter",
    "temperature",
    "first_layer_temperature",
    "bed_temperature",
    "first_layer_bed_temperature",
    "max_fan_speed",
];

/// The filament type a slot is written with: its material's, else PLA.
fn slot_type(filament: &FilamentValues) -> String {
    filament
        .get("filament_type")
        .and_then(|(v, _)| v.as_str())
        .unwrap_or("PLA")
        .to_owned()
}

/// MitCad's generic filament of a type, when it has one, and its name.
fn generic_filament(filament_type: &str) -> Option<(String, FilamentValues)> {
    let (name, values) = GENERIC_FILAMENTS
        .iter()
        .find(|(t, _)| t.eq_ignore_ascii_case(filament_type))?;
    let from = || crate::document::PrintFrom::Material(format!("generic {name}"));
    let mut out: FilamentValues = GENERIC_KEYS
        .iter()
        .zip(values)
        .map(|(key, value)| ((*key).to_owned(), (json!(value), from())))
        .collect();
    out.insert("filament_type".to_owned(), (json!(name), from()));
    Some((format!("generic {name}"), out))
}

/// The slots that took a value they did not set (mitcad#1052): by slot and
/// the filament the values came from, the keys' plain names.
pub(crate) type Filled = BTreeMap<(usize, String), Vec<&'static str>>;

/// A filament key's value per slot, as `own` reads it from a slot's
/// filament values (mitcad#1052). Where some slots set the key and others
/// do not, each of the others takes the value of MitCad's generic filament
/// of its type, else that of the first slot that sets it: the slicer's
/// lists are an entry per filament, so a key left out for one slot would
/// lose every slot's value (a PETG HF part's nozzle temperature beside a
/// part of the default material). A key no slot sets stays the slicer's;
/// the keys the export fills itself ([`OWN_FALLBACKS`]), a preset's name
/// kept per slicer and a filament's override of the printer's extruder
/// settings (`nil`, [`fill_overrides`]) are not filled here. `filled` gets
/// each filled slot's key.
pub(crate) fn slot_values(
    shared: &Shared<'_>,
    def: &'static KeyDef,
    own: impl Fn(&FilamentValues) -> Option<Value>,
    filled: &mut Filled,
) -> Vec<Option<Value>> {
    let slots = shared.slot_settings.len().max(1);
    let mut values: Vec<Option<Value>> = (0..slots).map(|s| own(shared.filament(s))).collect();
    if def.per_dialect || def.overrides_printer() || OWN_FALLBACKS.contains(&def.key) {
        return values;
    }
    let Some(first) = values.iter().position(Option::is_some) else {
        return values;
    };
    let first_value = values[first].clone();
    let first_name = shared.slot_settings[first].material_name.clone();
    for (slot, value) in values.iter_mut().enumerate() {
        if value.is_some() {
            continue;
        }
        let generic = generic_filament(&slot_type(shared.filament(slot)))
            .and_then(|(name, values)| own(&values).map(|v| (name, v)));
        let (source, taken) = match generic {
            Some(found) => found,
            None => (
                first_name.clone(),
                first_value.clone().unwrap_or(Value::Null),
            ),
        };
        *value = Some(taken);
        filled.entry((slot, source)).or_default().push(def.name);
    }
    values
}

/// The warnings of the filled slots (mitcad#1052): "Steel (filament 2) sets
/// no nozzle temperature, bed temperature: written as generic PLA's".
pub(crate) fn filled_warnings(shared: &Shared<'_>, filled: &Filled) -> Vec<String> {
    filled
        .iter()
        .map(|((slot, source), names)| {
            let material = &shared.slot_settings[*slot].material_name;
            let names: Vec<String> = names.iter().map(|n| lower_first(n)).collect();
            format!(
                "{material} (filament {}) sets no {}: written as {source}'s",
                slot + 1,
                names.join(", ")
            )
        })
        .collect()
}

/// A plain name inside a sentence: its first letter small.
fn lower_first(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) => c.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// The keys of the map in a set that a values map has, in the table's
/// order.
pub(crate) fn defs_in(
    set: PrintSet,
    values: &BTreeMap<String, Value>,
) -> impl Iterator<Item = (&'static KeyDef, &Value)> {
    print_keys::keys_in(set).filter_map(move |def| values.get(def.key).map(|v| (def, v)))
}
