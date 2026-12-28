// SPDX-License-Identifier: MIT
//! What a design's copy of a library item changes from it (mitcad#7111):
//! the settings of the copy that differ from the library item as it is
//! now, each with both values. The managers mark them and reset them to
//! the library's values, and agents read them from `library_items`.
//!
//! - The library's item is its newest file, whatever version the copy was
//!   made from and whether or not the design declined a newer one: the
//!   `changed` of a row says that the *library* changed elsewhere, its
//!   `changes` what the *copy* has otherwise.
//! - A setting only one of the two sets counts too: its other value is
//!   null.
//! - Values are compared as the key's values, not as stored: 2 and 2.0, or
//!   a color in capitals and not, are the same.
//! - Only settings with a plain name in the key table count. The slicers'
//!   own keys (`slicer`), and a printer's or a process's preset names per
//!   slicer, which no editor shows, do not; nor do a material's density
//!   and color, which are the material's own fields.
//! - A filament's preset name is one value per slicer: each slicer's is a
//!   change of its own, named by `slicer`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::print_keys::{self, Dialect, KeyDef, PrintSet};
use crate::print_library::ItemData;

/// The print settings a material keeps in fields of its own (its density,
/// its appearance's color).
const MATERIAL_FIELDS: [&str; 2] = ["filament_density", "filament_colour"];

/// The settings in which a design's copy (`mine`) differs from its library
/// item (`theirs`), in the key table's order: `key`, `value` (the copy's)
/// and `library` (the item's), null where it is not set; a filament's
/// preset name also `slicer`. Empty for items of two kinds.
pub(super) fn library_changes(mine: &ItemData, theirs: &ItemData) -> Vec<Value> {
    let (set, mine, theirs) = match (mine, theirs) {
        (
            ItemData::Material { material: mine, .. },
            ItemData::Material {
                material: theirs, ..
            },
        ) => (PrintSet::Filament, &mine.filament, &theirs.filament),
        (ItemData::Profile(mine), ItemData::Profile(theirs)) if mine.kind == theirs.kind => {
            (mine.kind.set(), &mine.values, &theirs.values)
        }
        _ => return Vec::new(),
    };
    values_changes(set, mine, theirs)
}

fn values_changes(
    set: PrintSet,
    mine: &BTreeMap<String, Value>,
    theirs: &BTreeMap<String, Value>,
) -> Vec<Value> {
    let mut changes = Vec::new();
    for def in print_keys::keys_in(set) {
        if set == PrintSet::Filament && MATERIAL_FIELDS.contains(&def.key) {
            continue;
        }
        let value = mine.get(def.key).filter(|v| !v.is_null());
        let library = theirs.get(def.key).filter(|v| !v.is_null());
        if def.per_dialect {
            if set != PrintSet::Filament {
                continue;
            }
            for dialect in def.dialects() {
                let value = preset(value, dialect);
                let library = preset(library, dialect);
                if value != library {
                    changes.push(json!({
                        "key": def.key,
                        "slicer": dialect.id(),
                        "value": value,
                        "library": library,
                    }));
                }
            }
        } else if !same_value(def, value, library) {
            changes.push(json!({"key": def.key, "value": value, "library": library}));
        }
    }
    changes
}

/// Whether two values of a key are the same value, however stored.
fn same_value(def: &KeyDef, a: Option<&Value>, b: Option<&Value>) -> bool {
    let (a, b) = match (a, b) {
        (None, None) => return true,
        (Some(a), Some(b)) => (a, b),
        _ => return false,
    };
    let parsed = |value| print_keys::Value::from_json(def, value);
    match (parsed(a), parsed(b)) {
        // The text has nine decimals: a difference no field shows is none.
        (Ok(a), Ok(b)) => a == b || a.to_string() == b.to_string(),
        _ => a == b,
    }
}

/// A slicer's own preset name in a value kept per slicer: its own entry
/// only (the export's stand-in from another slicer is no setting of it), a
/// plain text for every slicer; none when empty.
fn preset(value: Option<&Value>, dialect: Dialect) -> Option<&str> {
    let name = match value? {
        Value::Object(names) => names.get(dialect.id())?.as_str()?,
        value => value.as_str()?,
    };
    Some(name.trim()).filter(|name| !name.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(pairs: Value) -> BTreeMap<String, Value> {
        serde_json::from_value(pairs).unwrap()
    }

    #[test]
    fn equal_values_stored_otherwise_are_no_change() {
        let mine = values(json!({"perimeters": 2, "layer_height": 0.2, "fill_density": 15}));
        let theirs =
            values(json!({"perimeters": 2.0, "layer_height": "0.20", "fill_density": "15%"}));
        assert_eq!(
            values_changes(PrintSet::Process, &mine, &theirs),
            Vec::<Value>::new()
        );
    }

    #[test]
    fn changes_are_in_the_tables_order_with_null_for_unset() {
        let mine = values(json!({"perimeters": 4, "layer_height": 0.2, "no_such_key": 1}));
        let theirs = values(json!({"layer_height": 0.28, "fill_density": 15}));
        let changes = values_changes(PrintSet::Process, &mine, &theirs);
        assert_eq!(changes.len(), 3, "{changes:?}");
        let of = |key: &str| changes.iter().find(|c| c["key"] == key).unwrap().clone();
        assert_eq!(
            of("layer_height"),
            json!({"key": "layer_height", "value": 0.2, "library": 0.28})
        );
        assert_eq!(
            of("perimeters"),
            json!({"key": "perimeters", "value": 4, "library": null})
        );
        assert_eq!(
            of("fill_density"),
            json!({"key": "fill_density", "value": null, "library": 15})
        );
        let order: Vec<&str> = print_keys::keys_in(PrintSet::Process)
            .map(|d| d.key)
            .filter(|k| changes.iter().any(|c| c["key"] == *k))
            .collect();
        let listed: Vec<&str> = changes.iter().map(|c| c["key"].as_str().unwrap()).collect();
        assert_eq!(listed, order);
    }

    #[test]
    fn a_filaments_preset_is_compared_slicer_by_slicer() {
        let mine = values(json!({"filament_settings_id":
            {"bambu_studio": "Generic PLA", "prusaslicer": "Shop PLA"}, "filament_density": 1.3}));
        let theirs = values(json!({"filament_settings_id":
            {"bambu_studio": "Generic PLA ", "orcaslicer": "Other PLA"}}));
        let changes = values_changes(PrintSet::Filament, &mine, &theirs);
        assert!(
            changes.iter().all(|c| c["key"] == "filament_settings_id"),
            "{changes:?}"
        );
        let mut slicers: Vec<(&str, &Value, &Value)> = changes
            .iter()
            .map(|c| (c["slicer"].as_str().unwrap(), &c["value"], &c["library"]))
            .collect();
        slicers.sort_by_key(|(slicer, _, _)| *slicer);
        assert_eq!(
            slicers,
            [
                ("orcaslicer", &Value::Null, &json!("Other PLA")),
                ("prusaslicer", &json!("Shop PLA"), &Value::Null),
            ]
        );
    }

    #[test]
    fn a_printers_preset_names_are_not_shown_nor_counted() {
        let mine = values(json!({"printer_settings_id": {"bambu_studio": "Bench X"},
            "nozzle_diameter": 0.6}));
        let theirs = values(json!({"nozzle_diameter": 0.4}));
        let changes = values_changes(PrintSet::Printer, &mine, &theirs);
        assert_eq!(
            changes,
            [json!({"key": "nozzle_diameter", "value": 0.6, "library": 0.4})]
        );
    }
}
