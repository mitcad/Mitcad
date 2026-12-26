// SPDX-License-Identifier: MIT
//! What a design remembers of a slicer's user preset it was given
//! (mitcad#6767): the system preset it inherits from and the keys it sets
//! itself, on the printer or process profile or the material made of it.
//!
//! A 3MF project names the presets of its printer, process and filaments
//! and, per preset, the system preset it derives from and the keys that
//! differ from that one. A user preset is not a system preset, so it is
//! never its own parent; and the values it only inherits are not
//! differences. The import fills the inherited values in
//! ([`super::installed`]), so what the preset set itself has to be kept
//! beside them, with the values as they came in: a value changed in
//! MitCad afterwards differs too.
//!
//! The entries are kept by the slicer and the preset's **name**: they
//! count only while the profile or material still names that preset for
//! that slicer (`printer_settings_id`, `print_settings_id`,
//! `filament_settings_id`). Another preset chosen for it has no entry and
//! is written as a system preset of the slicer.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::source;
use crate::print_keys::{Dialect, PrintSet};

/// A user preset as it was imported.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UserPreset {
    /// The system preset it inherits from, past any user presets between;
    /// none when it names none or the import did not find it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inherits: Option<String>,
    /// The slicer's keys the preset sets itself, those of the user presets
    /// between it and its system preset too.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub own: BTreeSet<String>,
    /// The values it came in with, by MitCad key, the inherited ones too:
    /// what a value of the design is compared with.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, Value>,
    /// The slicer's own keys it came in with, as the text kept.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub slicer: BTreeMap<String, String>,
}

/// The user presets a profile or material was made of, by slicer id and
/// the preset's name.
pub type UserPresets = BTreeMap<String, BTreeMap<String, UserPreset>>;

/// Adds `more` to `presets`, over those of the same slicer and name.
pub fn add(presets: &mut UserPresets, more: &UserPresets) {
    for (dialect, by_name) in more {
        presets
            .entry(dialect.clone())
            .or_default()
            .extend(by_name.iter().map(|(n, p)| (n.clone(), p.clone())));
    }
}

/// Whether every slicer id is one.
pub fn check(presets: &UserPresets) -> Result<(), String> {
    match presets.keys().find(|id| Dialect::from_id(id).is_none()) {
        Some(id) => Err(format!("{id} is no slicer id")),
        None => Ok(()),
    }
}

/// The entries of `presets` that `names` names, by slicer id: the value of
/// a key that names a slicer's preset (`{"<slicer id>": name, ...}`, or
/// one name for every slicer). A slicer another one's name is lent to has
/// no entry of its own.
pub fn named(presets: &UserPresets, names: Option<&Value>) -> BTreeMap<String, UserPreset> {
    let name_for = |dialect: &str| match names? {
        Value::Object(by_dialect) => by_dialect.get(dialect)?.as_str(),
        name => name.as_str(),
    };
    presets
        .iter()
        .filter_map(|(dialect, by_name)| {
            let preset = by_name.get(name_for(dialect)?.trim())?;
            Some((dialect.clone(), preset.clone()))
        })
        .collect()
}

/// The user presets that a design's print settings name, by slicer id.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ChosenPresets {
    pub printer: BTreeMap<String, UserPreset>,
    pub process: BTreeMap<String, UserPreset>,
    pub filament: BTreeMap<String, UserPreset>,
}

impl ChosenPresets {
    /// Those of a layer.
    pub fn of(&self, set: PrintSet) -> &BTreeMap<String, UserPreset> {
        match set {
            PrintSet::Printer => &self.printer,
            PrintSet::Process => &self.process,
            PrintSet::Filament => &self.filament,
        }
    }
}

/// Whether a Bambu-family preset's fields are a user preset's, for a file
/// outside a slicer's data folder: by its `from`, else one that inherits
/// from another and is not a vendor's (only those say `instantiation`).
pub fn is_user_preset(map: &Map<String, Value>) -> bool {
    let text = |key: &str| {
        map.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
    };
    match text("from") {
        Some(from) => !from.eq_ignore_ascii_case("system"),
        None => !map.contains_key("instantiation") && text("inherits").is_some(),
    }
}

/// Whether a slicer's key is a setting a project may list as differing
/// from the system preset: not a preset's or a project's bookkeeping, nor
/// an id of the preset (its names, a filament's `filament_id` in either
/// form).
pub fn is_setting(key: &str) -> bool {
    !source::is_bookkeeping(key)
        && !key.ends_with("_settings_id")
        && !source::PROJECT_FORM
            .iter()
            .any(|(preset, project)| key == *preset || key == *project)
}

/// The settings a preset's fields set ([`is_setting`]), without an
/// applicability it leaves empty (`compatible_printers` of no printer: its
/// system preset's stay).
pub fn own_keys(map: &Map<String, Value>) -> impl Iterator<Item = String> + '_ {
    map.iter()
        .filter(|(key, value)| {
            is_setting(key)
                && !(source::PRESET_APPLICABILITY.contains(&key.as_str()) && is_empty(value))
        })
        .map(|(key, _)| key.clone())
}

/// Whether a value is nothing: no text, or a list of none.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.iter().all(is_empty),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_preset_counts_only_under_its_own_name_and_slicer() {
        let preset = UserPreset {
            inherits: Some("Shop PLA".to_owned()),
            ..UserPreset::default()
        };
        let presets: UserPresets = BTreeMap::from([(
            "orcaslicer".to_owned(),
            BTreeMap::from([("My PLA".to_owned(), preset.clone())]),
        )]);
        let of = |names: Value| named(&presets, Some(&names));
        let mine = BTreeMap::from([("orcaslicer".to_owned(), preset)]);
        assert_eq!(of(json!({"orcaslicer": "My PLA"})), mine);
        assert_eq!(of(json!("My PLA")), mine);
        assert!(of(json!({"orcaslicer": "Shop PLA"})).is_empty());
        assert!(of(json!({"bambu_studio": "My PLA"})).is_empty());
        assert!(named(&presets, None).is_empty());
        assert!(check(&presets).is_ok());
        assert!(check(&BTreeMap::from([("other".to_owned(), BTreeMap::new())])).is_err());
    }

    #[test]
    fn a_preset_s_own_keys_are_its_settings() {
        let map = json!({"name": "My PLA", "from": "User", "inherits": "Shop PLA",
                         "version": "1.0", "filament_settings_id": ["My PLA"],
                         "filament_id": "P1", "compatible_printers": [],
                         "compatible_prints_condition": "",
                         "filament_flow_ratio": ["0.95"]});
        let own: Vec<String> = own_keys(map.as_object().unwrap()).collect();
        assert_eq!(own, ["filament_flow_ratio"]);
    }

    #[test]
    fn a_loose_file_is_a_user_preset_by_its_from() {
        let user = |value: Value| is_user_preset(value.as_object().unwrap());
        assert!(user(json!({"name": "a", "from": "User"})));
        assert!(user(json!({"name": "a", "inherits": "b"})));
        assert!(!user(
            json!({"name": "a", "inherits": "b", "from": "system"})
        ));
        assert!(!user(
            json!({"name": "a", "inherits": "b", "instantiation": "true"})
        ));
        assert!(!user(json!({"name": "a"})));
        assert!(!user(json!({"name": "a", "inherits": ""})));
    }
}
