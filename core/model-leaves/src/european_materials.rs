// SPDX-License-Identifier: MIT
//! The European grades of the bundled material dataset (mitcad#7235):
//! structural, engineering and stainless steels, aluminum and copper
//! alloys, cast irons, plastics and structural timber as they are ordered
//! in Europe (S355J2, 42CrMo4, 1.4301, EN AW-6082 T6, PA66-GF30, C24).
//!
//! MitCad's own data (MIT), `core/model-leaves/data/european_materials.json`:
//! its `materials` are in the materials exchange format
//! (`crate::material_exchange`), as the rest of the dataset is. Beside them
//! the file has what the format has no fields for: the `sources` by a short
//! key, and in `details`, by entry id, the entry's look, the other names a
//! search finds it by (its number, its other writings and the usual
//! American counterpart, which lends no value), for each value the source it
//! was read from and what it is (a standard's least value, a typical one, a
//! timber's characteristic one; the thicknesses it holds for), and the
//! properties no public source gives. `docs/material-values.md` lists them.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::material_exchange::{self, FileFormat, MaterialRow};

/// The grades as the exchange format writes them, with their details.
pub(crate) const DATA: &str = include_str!("../data/european_materials.json");
/// Their name, as the dataset's sources list them and their references give
/// it.
pub const NAME: &str = "MitCad European material grades";
/// Their licence's SPDX identifier: MitCad's own data.
pub const LICENSE_ID: &str = "MIT";
/// What every entry's id starts with.
pub const ID_PREFIX: &str = "en_";

/// What a value is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueKind {
    /// The least one a standard or a maker promises.
    Minimum,
    /// A typical, nominal or mean one.
    Typical,
    /// A timber's characteristic one: 95 of 100 pieces have more.
    Characteristic,
}

/// What the size range a value holds for is measured of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RangeOf {
    Thickness,
    Diameter,
}

/// What a value of an entry is and where it was read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueNote {
    pub kind: ValueKind,
    /// The key of its source in the file; the queries give it in words.
    pub source: String,
    /// The sizes it holds for, mm: above `from`, up to `to`; of one size when
    /// the two are the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<RangeOf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<f64>,
    /// An elongation's gauge length as the standards write it: `A`, `A80`,
    /// `A50`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gauge: Option<String>,
}

/// What the file says of an entry beside its values.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Details {
    /// Its appearance in the appearance library.
    pub look: String,
    /// The other names a search finds it by.
    #[serde(default)]
    pub names: Vec<String>,
    /// Its values' notes by property (`density` too).
    pub values: BTreeMap<String, ValueNote>,
    /// The properties no public source gives.
    #[serde(default)]
    pub missing: Vec<String>,
}

/// The parts of the file the exchange format does not read.
#[derive(Deserialize)]
struct Extras {
    sources: BTreeMap<String, String>,
    details: BTreeMap<String, Details>,
}

fn extras() -> &'static Extras {
    static EXTRAS: LazyLock<Extras> = LazyLock::new(|| {
        serde_json::from_str(DATA).unwrap_or(Extras {
            sources: BTreeMap::new(),
            details: BTreeMap::new(),
        })
    });
    &EXTRAS
}

/// The grades as the file gives them, in the model's units.
pub(crate) fn rows() -> Vec<MaterialRow> {
    material_exchange::read(DATA, FileFormat::Json)
        .map(|read| read.rows)
        .unwrap_or_default()
}

/// What the file says of an entry beside its values; none for an entry of
/// another part of the dataset.
pub fn details(id: &str) -> Option<&'static Details> {
    extras().details.get(id)
}

/// The sources by their keys, in words (`Publisher, document, edition,
/// address`).
pub fn sources() -> &'static BTreeMap<String, String> {
    &extras().sources
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::material::{MaterialClass, PROPERTY_DEFS};
    use crate::material_dataset::{self, Region};
    use crate::sheet::process::SheetProcess;

    /// The properties each entry gives or lists as missing: those the
    /// ticket asks for. A printed part's and the fatigue values are not.
    const ASKED: [&str; 9] = [
        "youngs_modulus",
        "poissons_ratio",
        "yield_strength",
        "tensile_strength",
        "elongation",
        "max_service_temperature",
        "thermal_expansion",
        "thermal_conductivity",
        "specific_heat",
    ];

    #[test]
    fn the_file_reads_whole() {
        let extras: Extras = serde_json::from_str(DATA).unwrap();
        let read = material_exchange::read(DATA, FileFormat::Json).unwrap();
        assert!(read.errors.is_empty(), "{:?}", read.errors);
        let ids: BTreeSet<&str> = read.rows.iter().map(|r| r.id.as_deref().unwrap()).collect();
        assert_eq!(ids.len(), read.rows.len(), "an id twice");
        assert_eq!(
            ids,
            extras.details.keys().map(String::as_str).collect(),
            "each entry has its details"
        );
        let names: BTreeSet<&str> = read.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names.len(), read.rows.len(), "a name twice");
        for row in &read.rows {
            let id = row.id.as_deref().unwrap();
            assert!(id.starts_with(ID_PREFIX), "{id}");
            assert_eq!(row.reference.as_ref().unwrap().source, NAME, "{id}");
        }
    }

    /// Each property is given or listed as missing, never both; each value
    /// has a note, whose source the file lists; each source is used.
    #[test]
    fn each_value_has_its_source_and_each_missing_one_is_listed() {
        let mut used = BTreeSet::new();
        for row in rows() {
            let id = row.id.as_deref().unwrap();
            let details = details(id).unwrap();
            assert!(row.density.is_some(), "{id}");
            assert!(details.values.contains_key("density"), "{id}");
            for def in &PROPERTY_DEFS {
                let key = def.key;
                let given = row.properties.get(key).is_some();
                let noted = details.values.contains_key(key);
                let listed = details.missing.iter().any(|m| m == key);
                assert_eq!(given, noted, "{id}: {key} and its note");
                if ASKED.contains(&key) {
                    assert_ne!(given, listed, "{id}: {key} given or listed as missing");
                } else {
                    assert!(!given && !listed, "{id}: {key}");
                }
            }
            assert_eq!(
                details.values.len() + details.missing.len(),
                ASKED.len() + 1,
                "{id}: a note of no property"
            );
            for (key, note) in &details.values {
                assert!(
                    sources().contains_key(&note.source),
                    "{id}: {key} names {}",
                    note.source
                );
                used.insert(note.source.as_str());
                // A range says of what, and runs upwards.
                assert_eq!(
                    note.of.is_some(),
                    note.from.is_some() || note.to.is_some(),
                    "{id}: {key}"
                );
                if let (Some(from), Some(to)) = (note.from, note.to) {
                    assert!(from <= to, "{id}: {key} from {from} to {to}");
                }
                assert!(note.gauge.is_none() || key == "elongation", "{id}: {key}");
            }
        }
        let listed: BTreeSet<&str> = sources().keys().map(String::as_str).collect();
        assert_eq!(used, listed, "each source is used");
        for (key, source) in sources() {
            assert!(source.contains("https://"), "{key}: {source}");
        }
    }

    /// The yield strength is not above the tensile strength, and the two are
    /// of one source and one kind.
    #[test]
    fn the_strengths_of_a_grade_belong_together() {
        let mut both = 0;
        for row in rows() {
            let id = row.id.as_deref().unwrap();
            let p = &row.properties;
            let (Some(yields), Some(tensile)) = (p.yield_strength, p.tensile_strength) else {
                continue;
            };
            both += 1;
            assert!(yields <= tensile, "{id}: {yields} above {tensile}");
            let notes = &details(id).unwrap().values;
            let (a, b) = (&notes["yield_strength"], &notes["tensile_strength"]);
            assert_eq!((&a.source, a.kind), (&b.source, b.kind), "{id}");
        }
        assert!(both > 30, "{both}");
    }

    /// Each grade has its class, a look of the library and the sheet process
    /// its material is worked as: folded metal, laser cut plastic and wood.
    #[test]
    fn each_grade_has_its_class_look_and_sheet_process() {
        for row in rows() {
            let id = row.id.as_deref().unwrap();
            let (class, process) = match id.split('/').next().unwrap() {
                "en_plastic" => (MaterialClass::Plastic, SheetProcess::LaserSheet),
                "en_timber" => (MaterialClass::Wood, SheetProcess::LaserSheet),
                _ => (MaterialClass::Metal, SheetProcess::Metal),
            };
            let made = material_dataset::material(id).unwrap();
            assert_eq!(crate::material::material_class(&made), class, "{id}");
            assert_eq!(
                crate::material::material_sheet_process(&made),
                Some(process),
                "{id}"
            );
            let look = made.appearance.unwrap();
            assert!(
                crate::appearance::library_appearance(&look).is_some(),
                "{id}: {look}"
            );
            assert_eq!(material_dataset::region(id), Some(Region::European), "{id}");
        }
    }
}
