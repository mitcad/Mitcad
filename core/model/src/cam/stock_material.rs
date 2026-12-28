// SPDX-License-Identifier: MIT
//! What a setup's stock is made of (mitcad#7215, docs/cam.md, "The stock's
//! material"): a design material, taken from the body or picked by hand.
//! CAM keeps no materials of its own; the cutting group a material has
//! (`mitcad_model_leaves::material_machining`) stays inside.
//!
//! In the design file the setup's `stock_material` is `{"from": "body"}` or
//! `{"material": "<id>"}`. Files, templates and commands from before give a
//! cutting group's word (`"aluminium_6061"`), which means the material of
//! [`material_of_word`].

use mitcad_cam::cutting_data::{ShopNumbers, WorkMaterial};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::{CamTool, Cutting};
use crate::material::Material;

/// A setup's Stock Material as it is chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StockMaterial {
    /// The Stock Body's material, else the setup's bodies'; it follows them.
    FromBody,
    /// A material of the design or a built-in one, by its id.
    Material(String),
    /// A cutting group's word of a file or a template from before, until the
    /// design's next edit settles it (`document/stock_words.rs`).
    Word(WorkMaterial),
}

/// [`StockMaterial`] as a file writes it.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    material: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Source {
    Body,
}

impl Serialize for StockMaterial {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            StockMaterial::FromBody => Written {
                from: Some(Source::Body),
                material: None,
            }
            .serialize(serializer),
            StockMaterial::Material(id) => Written {
                from: None,
                material: Some(id.clone()),
            }
            .serialize(serializer),
            StockMaterial::Word(word) => word.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for StockMaterial {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Given {
            Text(String),
            Object(Written),
        }
        match Given::deserialize(deserializer)? {
            // Commands may give the choice as one text: a word of before, or
            // a material's id.
            Given::Text(text) if text == "from_body" => Ok(StockMaterial::FromBody),
            Given::Text(text) => Ok(match WorkMaterial::from_word(&text) {
                Some(word) => StockMaterial::Word(word),
                None => StockMaterial::Material(text),
            }),
            Given::Object(Written {
                from: Some(Source::Body),
                material: None,
            }) => Ok(StockMaterial::FromBody),
            Given::Object(Written {
                from: None,
                material: Some(id),
            }) => Ok(StockMaterial::Material(id)),
            Given::Object(_) => Err(serde::de::Error::custom(
                "a stock material is {\"from\": \"body\"} or {\"material\": \"<id>\"}",
            )),
        }
    }
}

/// The built-in material a cutting group's word means in a design, a
/// template or a command from before materials had their groups.
pub fn material_of_word(word: WorkMaterial) -> &'static str {
    match word {
        WorkMaterial::Steel1040 => "steel_1040",
        WorkMaterial::Steel4140 => "steel_4140",
        WorkMaterial::Stainless304 => "stainless_steel",
        WorkMaterial::Stainless316 => "stainless_316",
        WorkMaterial::Aluminium6061 => "aluminum",
        WorkMaterial::Aluminium7075 => "aluminum_7075",
        WorkMaterial::BrassC360 => "brass",
        WorkMaterial::CopperC110 => "copper",
        WorkMaterial::Plastic => "pom",
        WorkMaterial::Softwood => "wood_pine",
        WorkMaterial::Hardwood => "wood_oak",
        WorkMaterial::Mdf => "mdf_raw",
        WorkMaterial::Plywood => "plywood_birch",
        WorkMaterial::Titanium6Al4V => "titanium",
        WorkMaterial::CastIronGray => "cast_iron",
    }
}

/// What the speeds of a cut follow from the stock's material: its cutting
/// group, and its own numbers with its id when it has some.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StockCut {
    pub group: Option<WorkMaterial>,
    /// The id of a material with numbers of its own: the group's rows of the
    /// tools were worked out for other numbers and do not count for it.
    pub own: Option<String>,
    /// Those numbers.
    pub numbers: ShopNumbers,
}

impl StockCut {
    /// How a material is cut.
    pub fn of(material: &Material) -> StockCut {
        let machining = material.machining.unwrap_or_default();
        StockCut {
            group: machining.group,
            own: machining.has_numbers().then(|| material.id.clone()),
            numbers: machining.numbers,
        }
    }

    /// A cutting group by itself.
    pub fn group(group: Option<WorkMaterial>) -> StockCut {
        StockCut {
            group,
            ..StockCut::default()
        }
    }

    /// Whether two materials are cut alike.
    pub fn same_as(&self, other: &StockCut) -> bool {
        self.group == other.group && self.numbers == other.numbers
    }

    /// The material's numbers over the shop's for its group, each one given
    /// in its place (the calculator's `shop`).
    pub fn numbers_over(&self, shop: Option<ShopNumbers>) -> Option<ShopNumbers> {
        if self.own.is_none() {
            return shop;
        }
        let shop = shop.unwrap_or_default();
        let own = &self.numbers;
        Some(ShopNumbers {
            carbide_vc: own.carbide_vc.or(shop.carbide_vc),
            carbide_fz10: own.carbide_fz10.or(shop.carbide_fz10),
            hss_vc: own.hss_vc.or(shop.hss_vc),
            hss_fz10: own.hss_fz10.or(shop.hss_fz10),
            carbide_drill_vc: own.carbide_drill_vc.or(shop.carbide_drill_vc),
            carbide_drill_f10: own.carbide_drill_f10.or(shop.carbide_drill_f10),
            hss_drill_vc: own.hss_drill_vc.or(shop.hss_drill_vc),
            hss_drill_f10: own.hss_drill_f10.or(shop.hss_drill_f10),
            tap_vc: own.tap_vc.or(shop.tap_vc),
        })
    }
}

/// A tool's speeds and feeds for one material of the design, by its id: for
/// a material with numbers of its own. Never written into a tool library,
/// whose tools go to other designs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesignCutting {
    pub material: String,
    #[serde(flatten)]
    pub cutting: Cutting,
}

impl CamTool {
    /// Its own row for how the stock is cut: the material's when that has
    /// numbers of its own, else the cutting group's.
    pub fn row_for(&self, stock: &StockCut) -> Option<Cutting> {
        match &stock.own {
            Some(id) => self
                .design_cutting_data
                .iter()
                .find(|row| &row.material == id)
                .map(|row| row.cutting),
            None => self.material_row(stock.group).map(|row| row.cutting),
        }
    }

    /// The speeds and feeds an operation takes when its own are empty: the
    /// tool's row for how the stock is cut, else its plain ones.
    pub fn speeds_in(&self, stock: &StockCut) -> Option<Cutting> {
        self.row_for(stock).or(self.cutting)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::material::built_in_material;

    /// Every word means a built-in material that cuts like it, so that a
    /// design of before keeps its speeds.
    #[test]
    fn a_word_means_a_material_of_its_group() {
        for word in WorkMaterial::ALL {
            let material = built_in_material(material_of_word(word)).unwrap();
            assert_eq!(StockCut::of(material), StockCut::group(Some(word)));
        }
    }

    #[test]
    fn a_stock_material_is_read_as_files_and_commands_write_it() {
        let read = |value: Value| serde_json::from_value::<StockMaterial>(value);
        for (value, expected) in [
            (json!({"from": "body"}), StockMaterial::FromBody),
            (json!("from_body"), StockMaterial::FromBody),
            (
                json!({"material": "custom1"}),
                StockMaterial::Material("custom1".to_owned()),
            ),
            (
                json!("custom1"),
                StockMaterial::Material("custom1".to_owned()),
            ),
            (
                json!("aluminium_6061"),
                StockMaterial::Word(WorkMaterial::Aluminium6061),
            ),
        ] {
            assert_eq!(read(value).unwrap(), expected);
            let written = serde_json::to_value(&expected).unwrap();
            assert_eq!(read(written).unwrap(), expected);
        }
        // A word is written as it was: a design saved without an edit is the
        // same file.
        assert_eq!(
            serde_json::to_value(StockMaterial::Word(WorkMaterial::Mdf)).unwrap(),
            json!("mdf")
        );
        // An object's id is never taken for a word.
        assert_eq!(
            read(json!({"material": "mdf"})).unwrap(),
            StockMaterial::Material("mdf".to_owned())
        );
        for wrong in [
            json!({}),
            json!(3),
            json!({"from": "table"}),
            json!({"from": "body", "material": "steel"}),
        ] {
            assert!(read(wrong.clone()).is_err(), "{wrong}");
        }
    }

    #[test]
    fn own_numbers_go_over_the_shops() {
        let shop = ShopNumbers {
            carbide_vc: Some(150.0),
            tap_vc: Some(9.0),
            ..Default::default()
        };
        let plain = StockCut::group(Some(WorkMaterial::Steel1040));
        assert_eq!(plain.numbers_over(Some(shop)), Some(shop));
        assert_eq!(plain.numbers_over(None), None);
        let own = StockCut {
            own: Some("custom1".to_owned()),
            numbers: ShopNumbers {
                carbide_vc: Some(120.0),
                ..Default::default()
            },
            ..plain
        };
        let numbers = own.numbers_over(Some(shop)).unwrap();
        assert_eq!(numbers.carbide_vc, Some(120.0));
        assert_eq!(numbers.tap_vc, Some(9.0));
    }
}
