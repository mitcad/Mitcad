// SPDX-License-Identifier: MIT
//! The bundled material dataset (mitcad#1213): typical mechanical,
//! thermal and printing values of common metals and printing materials,
//! offline, from which the user picks a material and grade to start a
//! material of their own (`create_material`'s `dataset`). The application
//! says to check the values against the supplier's data.
//!
//! The data is third-party (Apache-2.0): `third_party/material-properties`
//! keeps it with its licence, its notice and how it was converted. It is
//! kept in the materials exchange format in its own units
//! (`crate::material_exchange`), which convert into the model's when it is
//! read. A material made from it is the user's own copy, which remembers
//! the entry (its `reference`: the dataset, material, grade and the data's
//! revision): a newer dataset never changes it.
//!
//! Beside it, MitCad's own woods and wood-based panels (mitcad#1552,
//! `core/model-leaves/data/wood_materials.json`, MIT): their densities and the
//! woods' Young's moduli, each entry's `reference` naming the public
//! source its values were checked against (`docs/material-files.md`), in
//! the class Wood. Both are searched and listed as one dataset, the
//! third-party materials first. Five common ones are also built-in
//! materials, their values read from here (mitcad#1706,
//! `crate::material::BUILT_IN_WOODS`).
//!
//! The thermal conductivities of both parts are MitCad's own data too
//! (mitcad#3333, `core/model-leaves/data/thermal_conductivity.json`, MIT), by
//! entry id, each from a public source; an entry none gives a value for is
//! listed there as missing and has none.
//!
//! The tensile strengths (mitcad#3353) are the third-party dataset's
//! ultimate strengths, in its file; the entries without one are
//! [`TENSILE_STRENGTH_MISSING`] and the woods and panels, whose sources
//! give none. No entry has a stress–strain curve: no source gives one.
//!
//! mitcad#5713: the elongation at break is the third-party dataset's too,
//! in its file; every other property an entry's file does not give is
//! MitCad's own where a public source gives it ([`SUPPLEMENTS`], one file
//! per property, each value with its source, an entry without one listed
//! as missing). The built-in materials take their values from here
//! (`crate::material::BUILT_IN_DATASET`), ten of them from MitCad's own
//! entries of their ids ([`own_entries`]), which the search does not list.
//!
//! mitcad#7235: the European grades (`crate::european_materials`, MitCad's
//! own data) are the dataset's third part, after the woods and panels. Each
//! of their values has its own source and says what it is; a grade is found
//! by its number and its American counterpart too, and the grades of one
//! [`Region`] alone can be listed.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;

use crate::european_materials;
use crate::material::{Material, MaterialReference, property_def};
use crate::material_exchange::{self, FileFormat, MaterialRow};
use crate::material_units::{model_unit, parse_unit, significant};

/// The dataset as the exchange format writes it, in its own units.
const DATA: &str = include_str!("../../../third_party/material-properties/materials.json");
/// MitCad's own woods and panels (mitcad#1552), in the same format.
const WOOD_DATA: &str = include_str!("../data/wood_materials.json");
/// Their name, as the dataset's sources list them.
pub const WOOD_NAME: &str = "MitCad wood and panel materials";
/// Their licence's SPDX identifier: MitCad's own data.
pub const WOOD_LICENSE_ID: &str = "MIT";
/// Its licence, which the application shows with the other licences.
pub const LICENSE: &str = include_str!("../../../third_party/material-properties/LICENSE");
/// Its notice: the attribution and the changes made to it.
pub const NOTICE: &str = include_str!("../../../third_party/material-properties/NOTICE");
/// Its name, as its materials' references give it.
pub const NAME: &str = "material-properties dataset";
/// Its licence's SPDX identifier.
pub const LICENSE_ID: &str = "Apache-2.0";
/// What the application says of its values, in one line. Not that they are
/// typical: a European grade's are often a standard's least (mitcad#7500).
pub const CAUTION: &str = "Check the values against the supplier's data.";

/// The third-party entries without a tensile strength (mitcad#3353): the
/// source gives none for the first two, and the third's is below its own
/// yield strength, so it is left out (`third_party/material-properties`).
/// The woods and panels have none either. Listed, not guessed.
pub const TENSILE_STRENGTH_MISSING: [&str; 3] = [
    "lowalloysteel/hy-80/default",
    "lowalloysteel/hy-100/default",
    "lowalloysteel/astm_a533/class_3",
];

/// The dataset's sources, `(name, SPDX licence)`, in its order.
pub fn sources() -> [(&'static str, &'static str); 3] {
    [
        (NAME, LICENSE_ID),
        (WOOD_NAME, WOOD_LICENSE_ID),
        (european_materials::NAME, european_materials::LICENSE_ID),
    ]
}

/// Where a grade is from (mitcad#7235): whose standards name it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Region {
    European,
    American,
}

impl Region {
    /// Its id in queries: `european` or `american`.
    pub fn id(self) -> &'static str {
        match self {
            Region::European => "european",
            Region::American => "american",
        }
    }

    /// A region by its id (any case).
    pub fn from_id(text: &str) -> Option<Region> {
        [Region::European, Region::American]
            .into_iter()
            .find(|r| r.id().eq_ignore_ascii_case(text.trim()))
    }
}

/// Where an entry's grade is from: MitCad's European grades, or the
/// third-party dataset's metals, which are American grades. None for the
/// printing materials, the woods and the panels, which are no region's
/// grades, and for an id the dataset has not.
pub fn region(id: &str) -> Option<Region> {
    if id.starts_with(european_materials::ID_PREFIX) {
        return entry(id).map(|_| Region::European);
    }
    let no_grade = ["3dprinting/", "wood/", "panel/"];
    if no_grade.iter().any(|part| id.starts_with(part)) {
        return None;
    }
    entry(id).map(|_| Region::American)
}

/// The dataset's materials, each with its entry id (`aluminum/2014/t6`,
/// `wood/oak`, `en_steel/s355j2`), in its order (the third-party ones, the
/// woods and panels, then the European grades of mitcad#7235), in the
/// model's units, with MitCad's own values of the properties the first two
/// parts' files do not give ([`SUPPLEMENTS`]: the thermal conductivities of
/// mitcad#3333, the values of mitcad#5713).
pub fn entries() -> &'static [MaterialRow] {
    static ENTRIES: LazyLock<Vec<MaterialRow>> = LazyLock::new(|| {
        [DATA, WOOD_DATA]
            .into_iter()
            .flat_map(|text| {
                material_exchange::read(text, FileFormat::Json)
                    .map(|read| read.rows)
                    .unwrap_or_default()
            })
            .map(supplemented)
            .chain(european_materials::rows())
            .collect()
    });
    &ENTRIES
}

/// A row with MitCad's own values of the properties it does not give,
/// by its id ([`SUPPLEMENTS`]); a value the row gives stays. And with what
/// it cuts like (mitcad#7215, `crate::material_machining`).
fn supplemented(mut row: MaterialRow) -> MaterialRow {
    let Some(id) = row.id.clone() else {
        return row;
    };
    row.machining = crate::material_machining::bundled_machining(&id);
    for (key, _) in SUPPLEMENTS {
        if row.properties.get(key).is_none()
            && let Some(value) = supplement_values(key).get(&id)
        {
            row.properties.set(key, Some(*value));
        }
    }
    row
}

/// MitCad's own values of the dataset's entries and of the built-in
/// materials ([`own_entries`]), one property per file, by entry id (MIT;
/// `docs/material-files.md`): the third-party dataset gives no thermal
/// conductivity (mitcad#3333), no specific heat, and its thermal expansion,
/// Young's modulus and Poisson's ratio only for some entries (mitcad#5713).
/// Each value is a public source's, which the file names with it; an entry
/// no public source gives a value for is listed as missing there and has
/// none. The property's key and its file.
pub const SUPPLEMENTS: [(&str, &str); 12] = [
    (
        "thermal_conductivity",
        include_str!("../data/thermal_conductivity.json"),
    ),
    (
        "thermal_expansion",
        include_str!("../data/thermal_expansion.json"),
    ),
    ("specific_heat", include_str!("../data/specific_heat.json")),
    (
        "max_service_temperature",
        include_str!("../data/max_service_temperature.json"),
    ),
    (
        "youngs_modulus",
        include_str!("../data/youngs_modulus.json"),
    ),
    (
        "poissons_ratio",
        include_str!("../data/poissons_ratio.json"),
    ),
    (
        "yield_strength",
        include_str!("../data/yield_strength.json"),
    ),
    ("elongation", include_str!("../data/elongation.json")),
    (
        "tensile_strength",
        include_str!("../data/tensile_strength.json"),
    ),
    // A printed part's values along and across its layers (mitcad#5986).
    (
        "tensile_strength_xy",
        include_str!("../data/tensile_strength_xy.json"),
    ),
    (
        "tensile_strength_z",
        include_str!("../data/tensile_strength_z.json"),
    ),
    (
        "youngs_modulus_z",
        include_str!("../data/youngs_modulus_z.json"),
    ),
];

/// A value of a supplement file: a number in the file's unit (the thermal
/// conductivities of mitcad#3333, whose sources `docs/material-files.md`
/// lists by alloy) or the number with the key of its source in the file's
/// `sources` and, when the source gives it in another unit, that unit
/// (`uin/(in*F)`), as the source writes it.
#[derive(Deserialize)]
#[serde(untagged)]
enum SupplementValue {
    Plain(f64),
    Sourced {
        value: f64,
        #[serde(default)]
        unit: Option<String>,
        source: String,
    },
}

impl SupplementValue {
    fn value(&self) -> f64 {
        match self {
            SupplementValue::Plain(value) | SupplementValue::Sourced { value, .. } => *value,
        }
    }

    fn unit(&self) -> Option<&str> {
        match self {
            SupplementValue::Plain(_) => None,
            SupplementValue::Sourced { unit, .. } => unit.as_deref(),
        }
    }

    fn source(&self) -> Option<&str> {
        match self {
            SupplementValue::Plain(_) => None,
            SupplementValue::Sourced { source, .. } => Some(source),
        }
    }
}

/// A supplement file as it is written.
#[derive(Deserialize)]
struct SupplementFile {
    /// The property it gives (a key of `crate::material::PROPERTY_DEFS`).
    #[serde(default)]
    property: Option<String>,
    /// The values' unit, as the materials files write it (`W/(m*K)`);
    /// none for a ratio.
    #[serde(default)]
    unit: Option<String>,
    /// The sources by a short key: the publisher, the document and its
    /// address.
    #[serde(default)]
    sources: BTreeMap<String, String>,
    /// The values by entry id, in `unit`.
    values: BTreeMap<String, SupplementValue>,
    /// The entries no public source gives a value for.
    #[serde(default)]
    missing: Vec<String>,
}

/// A property's supplement file; none when it names another property.
fn supplement_file(key: &str) -> Option<SupplementFile> {
    let (_, text) = SUPPLEMENTS.iter().find(|(k, _)| *k == key)?;
    serde_json::from_str::<SupplementFile>(text)
        .ok()
        .filter(|file| file.property.as_deref().is_none_or(|p| p == key))
}

/// MitCad's own values of a property ([`SUPPLEMENTS`]) by entry id, in
/// the model's unit: those a public source gives. Empty for a property
/// without a file.
pub fn supplement_values(key: &str) -> &'static BTreeMap<String, f64> {
    static VALUES: LazyLock<BTreeMap<&'static str, BTreeMap<String, f64>>> = LazyLock::new(|| {
        SUPPLEMENTS
            .iter()
            .map(|(key, _)| {
                let values = supplement_file(key)
                    .and_then(|file| {
                        let quantity = property_def(key)?.quantity;
                        let unit = |word: Option<&str>| match word {
                            Some(word) => parse_unit(quantity, word),
                            None => Some(model_unit(quantity)),
                        };
                        let file_unit = unit(file.unit.as_deref())?;
                        Some(
                            file.values
                                .iter()
                                .filter_map(|(id, v)| {
                                    let unit = match v.unit() {
                                        Some(word) => unit(Some(word))?,
                                        None => file_unit,
                                    };
                                    let converted = unit.to_model(v.value());
                                    // Without the noise of the
                                    // conversion, as the files' values.
                                    let value =
                                        significant(converted, 12).parse().unwrap_or(converted);
                                    Some((id.clone(), value))
                                })
                                .collect(),
                        )
                    })
                    .unwrap_or_default();
                (*key, values)
            })
            .collect()
    });
    static EMPTY: BTreeMap<String, f64> = BTreeMap::new();
    VALUES.get(key).unwrap_or(&EMPTY)
}

/// The entries no public source gives a property's value for: listed, not
/// guessed.
pub fn supplement_missing(key: &str) -> Vec<String> {
    supplement_file(key).map(|f| f.missing).unwrap_or_default()
}

/// The source a supplement file names for an entry's value, in words
/// (`Publisher, document, address`); none for a value without one.
pub fn supplement_source(key: &str, id: &str) -> Option<String> {
    let file = supplement_file(key)?;
    let source = file.values.get(id)?.source()?;
    file.sources.get(source).cloned()
}

/// The dataset entries' thermal conductivities by entry id, W/(m·K)
/// (mitcad#3333): those a public source gives.
pub fn conductivities() -> &'static BTreeMap<String, f64> {
    supplement_values("thermal_conductivity")
}

/// The dataset entries no public source gives a thermal conductivity for
/// (mitcad#3333): listed, not guessed.
pub fn conductivities_missing() -> Vec<String> {
    supplement_missing("thermal_conductivity")
}

/// MitCad's own materials behind the built-in ones the third-party dataset
/// has none of (mitcad#5713, `core/model-leaves/data/built_in_materials.json`,
/// MIT): copper, brass, glass, water, standard resin, carbon fiber, balsa,
/// spruce and, since mitcad#7215, Steel 1040 and POM, by the built-in's id,
/// with their density and source; their other values are the supplements'
/// ([`SUPPLEMENTS`]). Not entries of the dataset's search.
const BUILT_IN_DATA: &str = include_str!("../data/built_in_materials.json");

/// MitCad's own materials behind the built-in ones (mitcad#5713), in the
/// model's units with their supplements' values.
pub fn own_entries() -> &'static [MaterialRow] {
    static OWN: LazyLock<Vec<MaterialRow>> = LazyLock::new(|| {
        material_exchange::read(BUILT_IN_DATA, FileFormat::Json)
            .map(|read| read.rows)
            .unwrap_or_default()
            .into_iter()
            .map(supplemented)
            .collect()
    });
    &OWN
}

/// One of [`own_entries`] by its id (the built-in material's).
pub fn own_entry(id: &str) -> Option<&'static MaterialRow> {
    own_entries().iter().find(|r| r.id.as_deref() == Some(id))
}

/// An entry by its id.
pub fn entry(id: &str) -> Option<&'static MaterialRow> {
    entries().iter().find(|r| r.id.as_deref() == Some(id))
}

/// The other names a search finds an entry by (mitcad#7235): a European
/// grade's number, other writings and usual American counterpart. None for
/// the other entries.
pub fn other_names(id: &str) -> &'static [String] {
    european_materials::details(id)
        .map(|d| d.names.as_slice())
        .unwrap_or_default()
}

/// The entry a material was made from, by the reference it keeps; none when
/// it names no entry (a data sheet of the user's own, or one edited since).
pub fn entry_of(reference: &MaterialReference) -> Option<&'static MaterialRow> {
    entries()
        .iter()
        .find(|row| row.reference.as_ref() == Some(reference))
}

/// The entries a search finds: those whose name, material, grade, id or
/// other names ([`other_names`]) hold every word of `text` (any case); all
/// for an empty text.
pub fn search(text: &str) -> Vec<&'static MaterialRow> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    entries()
        .iter()
        .filter(|row| {
            let reference = row.reference.as_ref();
            let names = other_names(row.id.as_deref().unwrap_or("")).iter();
            let haystack = [
                Some(row.name.as_str()),
                row.id.as_deref(),
                reference.and_then(|r| r.material.as_deref()),
                reference.and_then(|r| r.grade.as_deref()),
            ]
            .into_iter()
            .flatten()
            .chain(names.map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
            .replace('_', " ");
            words.iter().all(|w| haystack.contains(w.as_str()))
        })
        .collect()
}

/// A material of an entry's values (no id yet), with its reference and the
/// library's appearance of its kind.
pub fn material(id: &str) -> Option<Material> {
    entry(id).map(|row| {
        let mut material = row.material("");
        material.appearance = Some(appearance_of(id).to_owned());
        material
    })
}

/// The library's looks of the woods and panels (mitcad#1552), one each.
const WOOD_LOOKS: &[(&str, &str)] = &[
    ("panel/chipboard", "panel_chipboard"),
    ("panel/mdf_raw", "panel_mdf"),
    ("panel/osb3", "panel_osb"),
    ("panel/plywood_birch", "plywood_birch"),
    ("panel/plywood_eucalyptus", "plywood_eucalyptus"),
    ("panel/plywood_pine", "plywood_pine"),
    ("panel/plywood_spruce", "plywood_spruce"),
    ("wood/birch", "wood_birch"),
    ("wood/cedar", "wood_cedar"),
    ("wood/cherry", "wood_cherry"),
    ("wood/douglas_fir", "wood_douglas_fir"),
    ("wood/eucalyptus", "wood_eucalyptus"),
    ("wood/maple", "wood_maple"),
    ("wood/oak", "wood_oak"),
    ("wood/pine", "wood_pine"),
    ("wood/teak", "wood_teak"),
    ("wood/walnut", "wood_walnut"),
];

/// The library's appearance of an entry: a wood's or a panel's own look, a
/// European grade's from its file (mitcad#7235), else by its file: anodized
/// aluminium, polished stainless steel, cast iron, copper, white plastic for
/// the printing materials, else satin steel.
pub fn appearance_of(id: &str) -> &'static str {
    if let Some(details) = european_materials::details(id) {
        return &details.look;
    }
    if let Some((_, look)) = WOOD_LOOKS.iter().find(|(entry, _)| *entry == id) {
        return look;
    }
    match id.split('/').next().unwrap_or("") {
        "aluminum" => "aluminum_anodized",
        "stainlesssteel" => "steel_polished",
        "castiron" => "cast_iron",
        "copper" => "copper",
        "3dprinting" => "plastic_white",
        _ => "steel_satin",
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::material::MaterialClass;

    /// The dataset's entries without the European grades (mitcad#7235),
    /// whose own values and lists `crate::european_materials` tests.
    fn first_two_parts() -> impl Iterator<Item = &'static MaterialRow> {
        let european = |r: &MaterialRow| {
            r.id.as_deref()
                .is_some_and(|id| id.starts_with(european_materials::ID_PREFIX))
        };
        entries().iter().filter(move |r| !european(r))
    }

    /// How many of their 136 entries have each property (mitcad#5713), in
    /// `crate::material::PROPERTY_DEFS`' order.
    const EXPECTED_COUNTS: [(&str, usize); 13] = [
        ("youngs_modulus", 136),
        ("poissons_ratio", 125),
        ("yield_strength", 112),
        ("tensile_strength", 116),
        ("elongation", 114),
        // A printed part's values along and across its layers
        // (mitcad#5986): PLA, PETG, ABS and ASA.
        ("tensile_strength_xy", 4),
        ("tensile_strength_z", 4),
        ("youngs_modulus_z", 4),
        // Fatigue (mitcad#6150): the dataset's sources give none.
        ("endurance_limit", 0),
        ("max_service_temperature", 60),
        ("thermal_expansion", 115),
        ("thermal_conductivity", 119),
        ("specific_heat", 107),
    ];

    /// How many European grades there are and how many have each property
    /// (mitcad#7235).
    const EUROPEAN_GRADES: usize = 56;
    const EUROPEAN_COUNTS: [(&str, usize); 13] = [
        ("youngs_modulus", 51),
        ("poissons_ratio", 49),
        ("yield_strength", 49),
        ("tensile_strength", 51),
        ("elongation", 54),
        ("tensile_strength_xy", 0),
        ("tensile_strength_z", 0),
        ("youngs_modulus_z", 0),
        ("endurance_limit", 0),
        ("max_service_temperature", 22),
        ("thermal_expansion", 54),
        ("thermal_conductivity", 49),
        ("specific_heat", 54),
    ];

    #[test]
    fn the_dataset_reads_whole_in_the_models_units() {
        let read = material_exchange::read(DATA, FileFormat::Json).unwrap();
        assert!(read.errors.is_empty(), "{:?}", read.errors);
        assert_eq!(read.rows.len(), 119);
        let wood = material_exchange::read(WOOD_DATA, FileFormat::Json).unwrap();
        assert!(wood.errors.is_empty(), "{:?}", wood.errors);
        assert_eq!(wood.rows.len(), 17);
        let european = european_materials::rows().len();
        assert_eq!(entries().len(), 119 + 17 + european);
        for (i, row) in entries().iter().enumerate() {
            let id = row.id.as_deref().unwrap();
            assert!(crate::material::valid_id(id), "{id}");
            assert!(row.density.is_some(), "{id}");
            // The third-party ones name their dataset, MitCad's own woods
            // the source of their values.
            let source = &row.reference.as_ref().unwrap().source;
            assert_eq!(source == NAME, i < 119, "{id}: {source}");
            assert_eq!(
                entries().iter().filter(|r| r.id == row.id).count(),
                1,
                "{id}"
            );
            row.material("x")
                .check()
                .unwrap_or_else(|e| panic!("{id}: {e}"));
            let look = material(id).unwrap().appearance.unwrap();
            assert!(
                crate::appearance::library_appearance(&look).is_some(),
                "{id}: {look}"
            );
        }
        // 0.101 lb/in³ and 10 500 000 psi, as g/cm³ and MPa.
        let al = entry("aluminum/2014/t6").unwrap();
        assert_eq!(al.name, "Aluminum 2014, T6");
        assert_eq!(al.class, Some(MaterialClass::Metal));
        assert!((al.density.unwrap() - 2.795_670_375_730_52).abs() < 1e-9);
        assert!((al.properties.youngs_modulus.unwrap() - 72_394.951_578_267_8).abs() < 1e-6);
        assert_eq!(al.properties.poissons_ratio, Some(0.33));
        // A printing material's temperatures are its print settings: 356
        // to 446 °F is 180 to 230 °C, the midpoint 205 °C.
        let pla = entry("3dprinting/pla/default").unwrap();
        assert_eq!(pla.filament["temperature"], json!(205.0));
        assert_eq!(pla.filament["nozzle_temperature_range_low"], json!(180));
        assert_eq!(pla.filament["nozzle_temperature_range_high"], json!(230));
        assert_eq!(pla.properties.max_service_temperature, Some(52.2222222222));
        let reference = pla.reference.as_ref().unwrap();
        assert_eq!(
            (reference.material.as_deref(), reference.grade.as_deref()),
            (Some("PLA"), Some("Default"))
        );
    }

    /// Every row the dataset's and the built-ins' files give, before
    /// MitCad's supplements: the third-party entries, the woods and panels
    /// and MitCad's own entries behind built-in materials.
    fn raw_rows() -> Vec<MaterialRow> {
        [DATA, WOOD_DATA, BUILT_IN_DATA]
            .into_iter()
            .flat_map(|text| {
                material_exchange::read(text, FileFormat::Json)
                    .unwrap()
                    .rows
            })
            .collect()
    }

    /// mitcad#3333, mitcad#5713: for each property of MitCad's supplement
    /// files, every entry of the dataset and every own entry of a built-in
    /// material either has its value (from its file or the supplement) or
    /// is listed there as missing, never both; a supplement gives no value
    /// the entry's own file gives, names no entry there is not, gives each
    /// value in a unit it reads and names a source of its list for each
    /// value it adds (the conductivities of mitcad#3333 excepted, whose
    /// sources the documentation lists by alloy), and uses every source.
    #[test]
    fn every_entry_has_each_supplemented_value_or_is_listed_as_missing() {
        let raw = raw_rows();
        assert_eq!(raw.len(), 119 + 17 + own_entries().len());
        let all: Vec<&MaterialRow> = first_two_parts().chain(own_entries()).collect();
        for (key, text) in SUPPLEMENTS {
            let file: SupplementFile =
                serde_json::from_str(text).unwrap_or_else(|e| panic!("{key}: {e}"));
            assert_eq!(file.property.as_deref(), Some(key), "{key}");
            assert_eq!(
                supplement_values(key).len(),
                file.values.len(),
                "{key}: a value in a unit that does not read"
            );
            let missing = supplement_missing(key);
            for id in file.values.keys().chain(&missing) {
                assert!(
                    all.iter().any(|r| r.id.as_deref() == Some(id.as_str())),
                    "{key}: {id} is no entry"
                );
            }
            let mut used = std::collections::BTreeSet::new();
            for (id, value) in &file.values {
                match value.source() {
                    Some(source) => {
                        assert!(
                            file.sources.contains_key(source),
                            "{key}: {id} names the source {source}, which the file does not list"
                        );
                        used.insert(source.to_owned());
                    }
                    None => assert_eq!(key, "thermal_conductivity", "{id} names no source"),
                }
                let own = raw.iter().find(|r| r.id.as_deref() == Some(id.as_str()));
                assert!(
                    own.is_some_and(|r| r.properties.get(key).is_none()),
                    "{key}: {id} has its own value and MitCad's"
                );
            }
            for source in file.sources.keys() {
                assert!(
                    used.contains(source),
                    "{key}: the source {source} is unused"
                );
            }
            for row in &all {
                let id = row.id.as_deref().unwrap();
                // A printed part's values along and across its layers
                // (mitcad#5986) are of the printing materials only.
                if (key.ends_with("_xy") || key.ends_with("_z")) && !id.starts_with("3dprinting/") {
                    continue;
                }
                let listed = missing.iter().any(|m| m == id);
                match row.properties.get(key) {
                    Some(_) => assert!(!listed, "{key}: {id} has a value and is listed as missing"),
                    None => assert!(listed, "{key}: {id} has none and is not listed as missing"),
                }
                row.material("x")
                    .check()
                    .unwrap_or_else(|e| panic!("{id}: {e}"));
            }
        }
        // A few values as the files give them, in the model's unit.
        let value = |id: &str, key: &str| entry(id).unwrap().properties.get(key);
        assert_eq!(
            value("aluminum/6061/t6", "thermal_conductivity"),
            Some(167.0)
        );
        assert_eq!(
            value("titanium/ti-6al-4v/grade_5", "thermal_conductivity"),
            Some(6.7)
        );
        assert_eq!(conductivities().get("aluminum/6061/t6"), Some(&167.0));
        assert!(conductivities_missing().len() < 80);
        // A material made from an entry takes them.
        assert_eq!(
            material("aluminum/6061/t6")
                .unwrap()
                .properties
                .thermal_conductivity,
            Some(167.0)
        );
        // A source in words.
        assert!(supplement_source("specific_heat", "aluminum/6061/t6").is_some());
    }

    /// mitcad#5713: how many entries of the dataset (the third-party ones
    /// and the woods and panels) have each property, by its key, and how
    /// many of the European grades (mitcad#7235): a value
    /// that disappears from a file, or one added without its count here,
    /// fails.
    #[test]
    fn the_dataset_has_its_count_of_values_per_property() {
        let counts = |rows: &[&MaterialRow]| -> Vec<(&str, usize)> {
            crate::material::PROPERTY_DEFS
                .iter()
                .map(|d| {
                    let given = |r: &&&MaterialRow| r.properties.get(d.key).is_some();
                    (d.key, rows.iter().filter(given).count())
                })
                .collect()
        };
        let first: Vec<&MaterialRow> = first_two_parts().collect();
        assert_eq!(counts(&first), EXPECTED_COUNTS);
        let european = european_materials::rows();
        let european: Vec<&MaterialRow> = european.iter().collect();
        assert_eq!(european.len(), EUROPEAN_GRADES);
        assert_eq!(counts(&european), EUROPEAN_COUNTS);
        // The elongation is the source's (a share of 1) in %: 7 % for
        // aluminum 2014-T6, 21 % for ASTM A36.
        let elongation = |id: &str| entry(id).unwrap().properties.elongation;
        assert_eq!(elongation("aluminum/2014/t6"), Some(7.0));
        assert_eq!(elongation("carbonsteel/astm_a36/default"), Some(21.0));
        assert_eq!(elongation("3dprinting/pla/default"), Some(6.0));
    }

    /// mitcad#3353: every third-party entry has its tensile strength, at
    /// least its yield strength, or is listed as missing; the woods and
    /// panels have none; no entry has a stress–strain curve.
    #[test]
    fn every_entry_has_its_tensile_strength_or_is_listed_as_missing() {
        for id in TENSILE_STRENGTH_MISSING {
            assert!(entry(id).is_some(), "{id} is no dataset entry");
        }
        for (i, row) in first_two_parts().enumerate() {
            let id = row.id.as_deref().unwrap();
            let third_party = i < 119;
            let listed = TENSILE_STRENGTH_MISSING.contains(&id);
            assert!(row.properties.stress_strain_curve.is_empty(), "{id}");
            match row.properties.tensile_strength {
                Some(value) => {
                    assert!(third_party && !listed, "{id}");
                    if let Some(yield_strength) = row.properties.yield_strength {
                        assert!(value >= yield_strength, "{id}: {value} {yield_strength}");
                    }
                }
                None => assert!(!third_party || listed, "{id} has no tensile strength"),
            }
        }
        // 38 000 psi and 130 000 psi as MPa; a printing material's too.
        let value = |id: &str| entry(id).unwrap().properties.tensile_strength.unwrap();
        assert!((value("aluminum/6061/t6") - 262.000_777_140_398).abs() < 1e-6);
        assert!((value("titanium/ti-6al-4v/grade_5") - 896.318_448_111_887).abs() < 1e-6);
        assert!((value("3dprinting/pla/default") - 64.996_877_002_698).abs() < 1e-6);
        assert_eq!(
            material("aluminum/6061/t6")
                .unwrap()
                .properties
                .tensile_strength,
            Some(value("aluminum/6061/t6"))
        );
    }

    #[test]
    fn a_search_finds_by_name_material_and_grade() {
        let names =
            |text: &str| -> Vec<&str> { search(text).iter().map(|r| r.name.as_str()).collect() };
        assert_eq!(names("6061 t6"), ["Aluminum 6061, T6"]);
        assert_eq!(names("ti-6al-4v grade 5"), ["Titanium Ti-6Al-4V, Grade 5"]);
        assert!(names("petg").contains(&"PETG"));
        assert!(names("unobtainium").is_empty());
        assert_eq!(search("").len(), entries().len());
        // The woods by their names, ids and species (mitcad#1552).
        assert_eq!(names("oak"), ["Wood - Oak"]);
        assert_eq!(names("quercus"), ["Wood - Oak"]);
        assert_eq!(names("plywood birch"), ["Plywood - birch"]);
    }

    /// mitcad#7235: a European grade is found by its short name, its number,
    /// an older name and its American counterpart, which is a grade of its
    /// own and keeps its own values.
    #[test]
    fn a_european_grade_is_found_by_its_names_and_number() {
        let ids = |text: &str| -> Vec<&str> {
            search(text)
                .iter()
                .map(|r| r.id.as_deref().unwrap())
                .collect()
        };
        for text in ["S355J2", "s355j2", "1.0577", "St 52-3 N"] {
            assert_eq!(ids(text), ["en_steel/s355j2"], "{text}");
        }
        assert_eq!(ids("1.4301"), ["en_stainless/1_4301"]);
        assert_eq!(ids("X5CrNi18-10"), ["en_stainless/1_4301"]);
        assert_eq!(ids("1.7225"), ["en_steel/42crmo4/qt"]);
        assert_eq!(ids("6082"), ["en_aluminum/en_aw-6082/t6"]);
        assert!(ids("CW614N").iter().all(|id| id.starts_with("en_copper/")));
        assert_eq!(ids("CW614N").len(), 1);
        let found = ids("304");
        assert!(found.contains(&"en_stainless/1_4301"), "{found:?}");
        assert!(
            found.contains(&"stainlesssteel/aisi_304/default"),
            "{found:?}"
        );
        let density = |id: &str| entry(id).unwrap().density.unwrap();
        assert!(
            density("en_stainless/1_4301") != density("stainlesssteel/aisi_304/default"),
            "a counterpart lends no value"
        );
        // Where each part's grades are from.
        assert_eq!(region("en_steel/s355j2"), Some(Region::European));
        assert_eq!(region("aluminum/6061/t6"), Some(Region::American));
        for id in [
            "wood/oak",
            "panel/osb3",
            "3dprinting/pla/default",
            "en_x",
            "x",
        ] {
            assert_eq!(region(id), None, "{id}");
        }
        let american = entries()
            .iter()
            .filter(|r| region(r.id.as_deref().unwrap()) == Some(Region::American))
            .count();
        assert_eq!(american, 112);
        assert_eq!(Region::from_id("European"), Some(Region::European));
        assert_eq!(Region::from_id("asian"), None);
        // A material made of an entry names it by its reference.
        let made = material("en_steel/s355j2").unwrap().reference.unwrap();
        assert_eq!(
            entry_of(&made).unwrap().id.as_deref(),
            Some("en_steel/s355j2")
        );
        assert!(other_names("en_steel/s355j2").iter().any(|n| n == "1.0577"));
        assert!(other_names("aluminum/6061/t6").is_empty());
    }

    /// mitcad#1552: the woods and panels, each in the class Wood with its
    /// own look, its density, its Young's modulus (a panel's from MitCad's
    /// supplement, mitcad#5713), no yield strength, and its source.
    #[test]
    fn the_woods_and_panels_are_wood_with_their_values_and_looks() {
        // (id, name, kg/m³, GPa, source)
        let expected: [(&str, &str, f64, Option<f64>, &str); 17] = [
            (
                "panel/chipboard",
                "Chipboard",
                611.0,
                Some(1.6),
                "OEKOBAUDAT",
            ),
            ("panel/mdf_raw", "MDF - raw", 736.0, Some(2.2), "OEKOBAUDAT"),
            ("panel/osb3", "OSB/3", 610.0, Some(4.93), "EGGER"),
            (
                "panel/plywood_birch",
                "Plywood - birch",
                680.0,
                Some(10.048),
                "WISA",
            ),
            (
                "panel/plywood_eucalyptus",
                "Plywood - eucalyptus",
                600.0,
                Some(4.922),
                "S&J Woods",
            ),
            (
                "panel/plywood_pine",
                "Plywood - pine",
                500.0,
                Some(10.5),
                "Plytech",
            ),
            (
                "panel/plywood_spruce",
                "Plywood - spruce",
                460.0,
                Some(8.17),
                "WISA",
            ),
            (
                "wood/birch",
                "Wood - Birch",
                690.0,
                Some(13.86),
                "The Wood Database",
            ),
            (
                "wood/cedar",
                "Wood - Cedar",
                370.0,
                Some(7.66),
                "The Wood Database",
            ),
            (
                "wood/cherry",
                "Wood - Cherry",
                560.0,
                Some(10.3),
                "The Wood Database",
            ),
            (
                "wood/douglas_fir",
                "Wood - Douglas Fir",
                510.0,
                Some(12.17),
                "The Wood Database",
            ),
            (
                "wood/eucalyptus",
                "Wood - Eucalyptus",
                820.0,
                Some(18.76),
                "The Wood Database",
            ),
            (
                "wood/maple",
                "Wood - Maple",
                705.0,
                Some(12.62),
                "The Wood Database",
            ),
            (
                "wood/oak",
                "Wood - Oak",
                755.0,
                Some(12.15),
                "The Wood Database",
            ),
            (
                "wood/pine",
                "Wood - Pine",
                550.0,
                Some(10.08),
                "The Wood Database",
            ),
            (
                "wood/teak",
                "Wood - Teak",
                655.0,
                Some(12.28),
                "The Wood Database",
            ),
            (
                "wood/walnut",
                "Wood - Walnut",
                610.0,
                Some(11.59),
                "The Wood Database",
            ),
        ];
        let woods: Vec<&MaterialRow> = entries()
            .iter()
            .filter(|r| r.class == Some(MaterialClass::Wood))
            .filter(|r| region(r.id.as_deref().unwrap()).is_none())
            .collect();
        assert_eq!(woods.len(), expected.len());
        let mut looks = Vec::new();
        for (id, name, density, modulus, source) in expected {
            let row = entry(id).unwrap_or_else(|| panic!("{id} is missing"));
            assert_eq!(row.name, name, "{id}");
            assert_eq!(row.class, Some(MaterialClass::Wood), "{id}");
            // kg/m³ as g/cm³, GPa as MPa.
            assert!(
                (row.density.unwrap() - density / 1000.0).abs() < 1e-9,
                "{id}"
            );
            match modulus {
                Some(gpa) => assert!(
                    (row.properties.youngs_modulus.unwrap() - gpa * 1000.0).abs() < 1e-6,
                    "{id}"
                ),
                None => assert_eq!(row.properties.youngs_modulus, None, "{id}"),
            }
            // No yield strength: no source gives one; the other values
            // are MitCad's supplements' (mitcad#5713), which
            // `every_entry_has_each_supplemented_value_or_is_listed_as_missing`
            // checks.
            assert_eq!(row.properties.yield_strength, None, "{id}");
            assert!(row.filament.is_empty(), "{id}");
            assert_eq!(row.reference.as_ref().unwrap().source, source, "{id}");
            // Its own look, of the class Wood.
            let made = material(id).unwrap();
            assert_eq!(made.class, Some(MaterialClass::Wood), "{id}");
            let look = made.appearance.unwrap();
            assert_eq!(
                crate::appearance::library_class(&look),
                Some(MaterialClass::Wood),
                "{id}: {look}"
            );
            assert!(!looks.contains(&look), "{id}: {look} twice");
            looks.push(look);
        }
        assert_eq!(
            material("wood/oak").unwrap().appearance.as_deref(),
            Some("wood_oak")
        );
        assert_eq!(sources()[1], (WOOD_NAME, "MIT"));
    }
}
