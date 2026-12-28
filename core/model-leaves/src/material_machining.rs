// SPDX-License-Identifier: MIT
//! How a material is machined (mitcad#7215): its `machining` block, the
//! counterpart of its print settings.
//!
//! - **`group`**: the cutting group whose speeds and chip loads it takes
//!   (`mitcad_cam::cutting_data::WorkMaterial`: `steel_1040`,
//!   `aluminium_6061`, ...). The groups are the keys of the calculator's
//!   table, of the tools' `cutting_data` rows and of the shop's cutting data
//!   file. Several materials cut like one group (birch and oak are
//!   `hardwood`).
//! - **`numbers`**: numbers of its own, the same nine as the shop's
//!   ([`ShopNumbers`]), each replacing the group's.
//!
//! A material without the block, or without a group, has no cutting values:
//! nothing is guessed from its name, its class or its density. Which group
//! each built-in material and each entry of the bundled dataset has is data
//! (`core/model-leaves/data/machining.json`), by its alloy; those without one
//! are listed there with the reason.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use mitcad_cam::cutting_data::{ShopNumbers, WorkMaterial};
use serde::{Deserialize, Deserializer, Serialize};

/// A material's machining values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machining {
    /// What it cuts like; none: it has no cutting values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<WorkMaterial>,
    /// Its own numbers, over the shop's and the table's for its group.
    #[serde(default, skip_serializing_if = "no_numbers")]
    pub numbers: ShopNumbers,
}

fn no_numbers(numbers: &ShopNumbers) -> bool {
    *numbers == ShopNumbers::default()
}

/// The nine numbers by their keys, in the order the windows and the files
/// list them: cutting speeds (`_vc`) in m/min, a mill's chip load at a
/// 10 mm tool (`_fz10`) in mm per tooth, a drill's feed at a 10 mm drill
/// (`_f10`) in mm per revolution.
pub const NUMBER_KEYS: [&str; 9] = [
    "carbide_vc",
    "carbide_fz10",
    "hss_vc",
    "hss_fz10",
    "carbide_drill_vc",
    "carbide_drill_f10",
    "hss_drill_vc",
    "hss_drill_f10",
    "tap_vc",
];

/// A number by its key; none when it is not given or the key is none of
/// [`NUMBER_KEYS`].
pub fn number(numbers: &ShopNumbers, key: &str) -> Option<f64> {
    match key {
        "carbide_vc" => numbers.carbide_vc,
        "carbide_fz10" => numbers.carbide_fz10,
        "hss_vc" => numbers.hss_vc,
        "hss_fz10" => numbers.hss_fz10,
        "carbide_drill_vc" => numbers.carbide_drill_vc,
        "carbide_drill_f10" => numbers.carbide_drill_f10,
        "hss_drill_vc" => numbers.hss_drill_vc,
        "hss_drill_f10" => numbers.hss_drill_f10,
        "tap_vc" => numbers.tap_vc,
        _ => None,
    }
}

/// Sets a number by its key; false for a key there is not.
pub fn set_number(numbers: &mut ShopNumbers, key: &str, value: Option<f64>) -> bool {
    let field = match key {
        "carbide_vc" => &mut numbers.carbide_vc,
        "carbide_fz10" => &mut numbers.carbide_fz10,
        "hss_vc" => &mut numbers.hss_vc,
        "hss_fz10" => &mut numbers.hss_fz10,
        "carbide_drill_vc" => &mut numbers.carbide_drill_vc,
        "carbide_drill_f10" => &mut numbers.carbide_drill_f10,
        "hss_drill_vc" => &mut numbers.hss_drill_vc,
        "hss_drill_f10" => &mut numbers.hss_drill_f10,
        "tap_vc" => &mut numbers.tap_vc,
        _ => return false,
    };
    *field = value;
    true
}

/// Checks one number: above zero, as the shop's are.
pub fn check_number(key: &str, value: f64) -> Result<(), String> {
    if value.is_finite() && value > 0.0 && value < 10_000.0 {
        Ok(())
    } else {
        Err(format!("{key} must be above zero and below 10000"))
    }
}

impl Machining {
    /// A material that cuts like `group`, without numbers of its own.
    pub fn like(group: WorkMaterial) -> Machining {
        Machining {
            group: Some(group),
            numbers: ShopNumbers::default(),
        }
    }

    /// Whether it says nothing: such a block is not kept.
    pub fn is_empty(&self) -> bool {
        self.group.is_none() && no_numbers(&self.numbers)
    }

    /// Whether it has a number of its own.
    pub fn has_numbers(&self) -> bool {
        !no_numbers(&self.numbers)
    }

    /// Whether every number is one a cut can have.
    pub fn check(&self) -> Result<(), String> {
        NUMBER_KEYS
            .iter()
            .filter_map(|key| Some((key, number(&self.numbers, key)?)))
            .try_for_each(|(key, value)| check_number(key, value))
    }
}

/// A change of a material's machining values: the fields given; a `null`
/// takes one away.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachiningChange {
    #[serde(default, deserialize_with = "some")]
    pub group: Option<Option<WorkMaterial>>,
    /// The numbers by their keys ([`NUMBER_KEYS`]); all of them `null`:
    /// `numbers: null`.
    #[serde(default, deserialize_with = "some")]
    pub numbers: Option<Option<NumbersChange>>,
}

/// The numbers a change gives; a key there is not is refused.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NumbersChange(pub Vec<(&'static str, Option<f64>)>);

impl<'de> Deserialize<'de> for NumbersChange {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let given = BTreeMap::<String, Option<f64>>::deserialize(deserializer)?;
        given
            .into_iter()
            .map(|(key, value)| {
                NUMBER_KEYS
                    .into_iter()
                    .find(|known| *known == key)
                    .map(|known| (known, value))
                    .ok_or_else(|| {
                        serde::de::Error::custom(format!(
                            "{key} is no cutting number: {}",
                            NUMBER_KEYS.join(", ")
                        ))
                    })
            })
            .collect::<Result<_, _>>()
            .map(NumbersChange)
    }
}

/// A field given as `null` is `Some(None)`; one left out stays `None`.
fn some<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}

impl MachiningChange {
    /// The change that gives these values (an import's row).
    pub fn giving(machining: &Machining) -> MachiningChange {
        let numbers: Vec<_> = NUMBER_KEYS
            .into_iter()
            .filter_map(|key| Some((key, Some(number(&machining.numbers, key)?))))
            .collect();
        MachiningChange {
            group: machining.group.map(Some),
            numbers: (!numbers.is_empty()).then_some(Some(NumbersChange(numbers))),
        }
    }

    /// Applies the given fields; a block that says nothing any more goes.
    pub fn apply_to(&self, machining: &mut Option<Machining>) {
        let mut own = machining.unwrap_or_default();
        if let Some(group) = self.group {
            own.group = group;
        }
        match &self.numbers {
            Some(Some(NumbersChange(values))) => {
                for (key, value) in values {
                    set_number(&mut own.numbers, key, *value);
                }
            }
            Some(None) => own.numbers = ShopNumbers::default(),
            None => {}
        }
        *machining = (!own.is_empty()).then_some(own);
    }
}

/// The groups of the built-in materials and of the dataset's entries, as the
/// file writes them.
#[derive(Deserialize)]
struct GroupFile {
    /// By a built-in material's id, or an entry's id without its grade
    /// (`aluminum/6061`) or with it.
    groups: BTreeMap<String, WorkMaterial>,
    /// Those without a group, in the same way, with the reason.
    none: BTreeMap<String, String>,
}

fn group_file() -> &'static GroupFile {
    static FILE: LazyLock<GroupFile> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../data/machining.json"))
            .expect("the bundled machining groups read")
    });
    &FILE
}

/// What the bundled table says of a built-in material or a dataset entry:
/// its group, or the reason it has none; nothing for an id it does not know.
/// An alloy's grades (`aluminum/6061/t6`) have one group, for the table's
/// numbers are an alloy's.
pub fn bundled_group(id: &str) -> Option<Result<WorkMaterial, &'static str>> {
    let file = group_file();
    let of = |key: &str| {
        file.groups
            .get(key)
            .map(|group| Ok(*group))
            .or_else(|| file.none.get(key).map(|reason| Err(reason.as_str())))
    };
    of(id).or_else(|| of(id.rsplit_once('/')?.0))
}

/// The machining values a built-in material or a dataset entry comes with.
pub fn bundled_machining(id: &str) -> Option<Machining> {
    bundled_group(id)?.ok().map(Machining::like)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;

    use super::*;
    use crate::material::{Material, MaterialClass, built_in, built_in_material, material_class};
    use crate::material_dataset;

    /// mitcad#7215: every built-in material and every entry of the bundled
    /// dataset has a cutting group or is on the list of those without one;
    /// no key of the file is unused or on both lists. The European grades
    /// (mitcad#7235, `en_steel/s355j2`) are on the lists too: a family of
    /// entries the dataset has none of is not one of its unused keys, for the
    /// two came in side by side; one entry of it, and all its keys count.
    #[test]
    fn no_metal_plastic_or_wood_is_forgotten() {
        let entries = material_dataset::entries()
            .iter()
            .filter_map(|row| row.id.as_deref());
        let ids: Vec<&str> = built_in()
            .iter()
            .map(|m| m.id.as_str())
            .chain(entries)
            .collect();
        for id in &ids {
            assert!(bundled_group(id).is_some(), "{id} is on neither list");
        }
        let families: BTreeSet<&str> = ids
            .iter()
            .filter_map(|id| Some(id.split_once('/')?.0))
            .collect();
        let has_family = |key: &str| {
            key.split_once('/')
                .is_none_or(|(family, _)| families.contains(family))
        };
        let file = group_file();
        for key in file.groups.keys().chain(file.none.keys()) {
            assert!(
                !has_family(key)
                    || ids.iter().any(|id| id == key
                        || id
                            .rsplit_once('/')
                            .is_some_and(|(alloy, _)| alloy == key.as_str())),
                "{key} names no material"
            );
            assert!(
                !(file.groups.contains_key(key) && file.none.contains_key(key)),
                "{key} is on both lists"
            );
        }
        for (id, reason) in &file.none {
            assert!(!reason.trim().is_empty(), "{id} has no reason");
        }
    }

    /// The built-in materials' groups, as the user is told them.
    #[test]
    fn the_built_in_materials_cut_like_their_groups() {
        use WorkMaterial::*;
        for (id, group) in [
            ("steel", Some(Steel1040)),
            ("steel_1040", Some(Steel1040)),
            ("steel_4140", Some(Steel4140)),
            ("stainless_steel", Some(Stainless304)),
            ("stainless_316", Some(Stainless316)),
            ("cast_iron", Some(CastIronGray)),
            ("aluminum", Some(Aluminium6061)),
            ("aluminum_7075", Some(Aluminium7075)),
            ("copper", Some(CopperC110)),
            ("brass", Some(BrassC360)),
            ("titanium", Some(Titanium6Al4V)),
            ("abs", Some(Plastic)),
            ("pla", Some(Plastic)),
            ("nylon", Some(Plastic)),
            ("polycarbonate", Some(Plastic)),
            ("pom", Some(Plastic)),
            ("wood_pine", Some(Softwood)),
            ("wood_oak", Some(Hardwood)),
            ("wood_birch", Some(Hardwood)),
            ("plywood_birch", Some(Plywood)),
            ("mdf_raw", Some(Mdf)),
            ("glass", None),
            ("water", None),
            ("resin_standard", None),
        ] {
            let material = built_in_material(id).unwrap_or_else(|| panic!("no {id}"));
            assert_eq!(material.machining.and_then(|m| m.group), group, "{id}");
        }
        // Every group has a built-in material that cuts like it.
        for group in WorkMaterial::ALL {
            assert!(
                built_in()
                    .iter()
                    .any(|m| m.machining.is_some_and(|x| x.group == Some(group))),
                "{group:?}"
            );
        }
    }

    /// An entry's grades go by the alloy, and an alloy the table has no
    /// numbers for gets none.
    #[test]
    fn a_dataset_material_takes_its_alloys_group() {
        let group = |id: &str| {
            material_dataset::material(id)
                .unwrap_or_else(|| panic!("no {id}"))
                .machining
                .and_then(|m| m.group)
        };
        for grade in ["t4", "t6"] {
            assert_eq!(
                group(&format!("aluminum/6061/{grade}")),
                Some(WorkMaterial::Aluminium6061)
            );
        }
        assert_eq!(
            group("titanium/ti-6al-4v/grade_5"),
            Some(WorkMaterial::Titanium6Al4V)
        );
        assert_eq!(
            group("castiron/astm_a159/g3000"),
            Some(WorkMaterial::CastIronGray)
        );
        assert_eq!(group("castiron/astm_a536/grade_65-45-12"), None);
        assert_eq!(group("nickelalloys/inconel_718/annealed_aged"), None);
        assert_eq!(group("titanium/pure/grade_2"), None);
        // Only metals, plastics and woods have one.
        for material in built_in().iter().filter(|m| m.machining.is_some()) {
            assert!(
                matches!(
                    material_class(material),
                    MaterialClass::Metal
                        | MaterialClass::Plastic
                        | MaterialClass::FdmPlastic
                        | MaterialClass::Wood
                ),
                "{}",
                material.id
            );
        }
    }

    /// The European grades (mitcad#7235) by the same rule: an alloy the
    /// table has under its other name, a plastic whose speeds a source gives;
    /// else none, with the reason.
    #[test]
    fn a_european_grade_takes_its_alloys_group() {
        use WorkMaterial::*;
        for (id, group) in [
            ("en_steel/42crmo4/qt", Steel4140),
            ("en_stainless/1_4301", Stainless304),
            ("en_stainless/1_4404", Stainless316),
            ("en_castiron/en-gjl-250", CastIronGray),
            ("en_aluminum/en_aw-7075/t651", Aluminium7075),
            ("en_copper/cw004a/r250", CopperC110),
            ("en_copper/cw614n/r430", BrassC360),
            ("en_plastic/pa6", Plastic),
            ("en_timber/c24", Softwood),
        ] {
            assert_eq!(bundled_group(id), Some(Ok(group)), "{id}");
        }
        for id in [
            "en_steel/s355j2",
            "en_steel/c45/n",
            "en_stainless/1_4571",
            "en_castiron/en-gjs-400-15",
            "en_aluminum/en_aw-6082/t6",
            "en_plastic/pa66-gf30",
            "en_plastic/ptfe",
        ] {
            assert!(matches!(bundled_group(id), Some(Err(_))), "{id}");
            assert_eq!(bundled_machining(id), None, "{id}");
        }
    }

    /// The block is written only when it says something, and a file without
    /// it reads as before.
    #[test]
    fn the_block_is_written_only_when_it_is_there() {
        let mut material = built_in_material("aluminum").unwrap().clone();
        let text = serde_json::to_value(&material).unwrap();
        assert_eq!(text["machining"], json!({"group": "aluminium_6061"}));
        material.machining = None;
        let text = serde_json::to_value(&material).unwrap();
        assert!(text.get("machining").is_none());
        assert_eq!(serde_json::from_value::<Material>(text).unwrap(), material);
        // A word there is not is refused.
        let mut text = serde_json::to_value(&material).unwrap();
        text["machining"] = json!({"group": "cheese"});
        assert!(serde_json::from_value::<Material>(text).is_err());
    }

    #[test]
    fn a_change_gives_takes_and_checks_the_values() {
        let change = |value: serde_json::Value| -> MachiningChange {
            serde_json::from_value(value).unwrap()
        };
        let mut own = None;
        change(json!({"group": "titanium_6al4v", "numbers": {"carbide_vc": 55, "tap_vc": 4}}))
            .apply_to(&mut own);
        let given = own.unwrap();
        assert_eq!(given.group, Some(WorkMaterial::Titanium6Al4V));
        assert_eq!(given.numbers.carbide_vc, Some(55.0));
        assert!(given.has_numbers());
        assert_eq!(
            MachiningChange::giving(&given),
            change(json!({"group": "titanium_6al4v",
                "numbers": {"carbide_vc": 55, "tap_vc": 4}}))
        );
        // A number away, the others stay; then all of them.
        change(json!({"numbers": {"carbide_vc": null}})).apply_to(&mut own);
        assert_eq!(own.unwrap().numbers.carbide_vc, None);
        assert_eq!(own.unwrap().numbers.tap_vc, Some(4.0));
        change(json!({"numbers": null})).apply_to(&mut own);
        assert!(!own.unwrap().has_numbers());
        // Nothing left: no block.
        change(json!({"group": null})).apply_to(&mut own);
        assert_eq!(own, None);

        let wrong = |value| serde_json::from_value::<MachiningChange>(value).is_err();
        assert!(wrong(json!({"numbers": {"speed": 1}})));
        assert!(wrong(json!({"group": "cheese"})));
        for value in [0.0, -1.0, 10_000.0, f64::NAN] {
            let mut bad = Machining::like(WorkMaterial::Mdf);
            bad.numbers.hss_vc = Some(value);
            assert!(bad.check().is_err(), "{value}");
        }
        for key in NUMBER_KEYS {
            let mut numbers = ShopNumbers::default();
            assert!(set_number(&mut numbers, key, Some(1.5)));
            assert_eq!(number(&numbers, key), Some(1.5), "{key}");
        }
    }
}
