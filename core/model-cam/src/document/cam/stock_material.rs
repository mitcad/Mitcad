// SPDX-License-Identifier: MIT
//! What a setup says of its Stock Material and how its stock is cut
//! (mitcad#7215, docs/cam.md, "The stock's material"): which material that is
//! the model tells (`core/model/src/document/stock_words.rs`), since every
//! edit settles the words of older designs.

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::{Document, ModelError, invalid};
use crate::cam::{CamSetup, StockCut, StockMaterial, WorkMaterial, material_of_word};
use crate::kernel::Kernel;
use mitcad_model::material::{Material, built_in_material};
use mitcad_model::print_library::{ItemData, ItemKind, Libraries, LibraryKind};
use mitcad_model::{MaterialSource, StockFound};

/// What a setup says of its Stock Material that the user should see to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StockWarning {
    pub text: String,
    /// What helps: `choose` a material, `from_body`, or `set_values` (the
    /// material's cutting values).
    pub help: &'static str,
}

/// What this crate calls of this file, on a document.
pub(crate) trait CamStockMaterialOps<K: Kernel> {
    /// How a setup's stock is cut.
    fn stock_cut(&self, setup: &CamSetup) -> StockCut;

    /// How its stock was cut when its toolpaths' fingerprints were first
    /// made: by the word of before, else as without a material
    /// ([`CamSetup::cut_as`]).
    fn stock_cut_before(setup: &CamSetup) -> StockCut;

    /// The word of before of a setup, written down or not yet.
    fn word_before(setup: &CamSetup) -> Option<WorkMaterial>;

    /// The Stock Material a command gives, checked: a word as the material it
    /// means, a material by an id there is.
    fn given_stock(&self, given: StockMaterial) -> Result<StockMaterial, ModelError>;

    /// A material given by itself: one of the design's or a built-in's id, or
    /// a word's; none for From Body, which needs a setup's bodies, and for an
    /// id there is not.
    fn stock_given(&self, given: &StockMaterial) -> Option<&Material>;

    /// The name of a material given by itself.
    fn stock_name(&self, given: &StockMaterial) -> Option<String>;

    /// How a material given by itself is cut, with its name; none for From
    /// Body and for an id there is not. A word is the cutting group itself,
    /// by the group's name.
    fn stock_cut_of(&self, given: &StockMaterial) -> Option<(StockCut, String)>;

    /// The material a setup's stock is made of now, given by itself: the
    /// body's by its id; none without one.
    fn cam_stock_picked(&self, setup: &CamSetup) -> Option<StockMaterial>;

    /// How a setup's stock looks in Simulate: its material's `id`, `name` and
    /// `look`, its appearance's `color` (sRGB, 0 to 1), `metalness` and
    /// `roughness`; `look` is null for a material without an appearance, and
    /// all of it null without a material.
    fn cam_stock_look(&self, setup: &CamSetup) -> Value;

    /// The Stock Material a new setup starts with: From Body; when the
    /// bodies have no material, the one picked for the newest setup of the
    /// same bodies and stock body.
    fn new_stock(&self, setup: &CamSetup) -> StockMaterial;

    /// What the setup says of the material found for it; nothing on a lathe,
    /// whose setups have none, nor of one that is Not Given.
    fn stock_warning_of(&self, setup: &CamSetup, found: &StockFound<'_>) -> Option<StockWarning>;

    /// The setup's stock material as the queries give it: `id`, `name`,
    /// `from` (`body` or `picked`), whose it is (`source`: `stock_body`,
    /// `body`, `component` or `design`, and `owner`, its name), what it cuts
    /// like (`group`, `cuts_like`; null without one), whether it has numbers
    /// of its own, its `appearance`, why it has none (`missing`:
    /// `no_material`, `several`, `gone`), and the `warning` with what
    /// `help`s; null for one that is Not Given.
    fn stock_material_json(&self, setup: &CamSetup) -> Value;

    /// The same for a setup whose stock would be a library's material, before
    /// it is copied into the design (the setup panel's choice): the design's
    /// copy of it when there is one.
    fn library_stock_json(
        &self,
        setup: &CamSetup,
        libraries: &Libraries,
        library: LibraryKind,
        id: &str,
    ) -> Result<Value, ModelError>;

    /// Both, for the material found.
    fn stock_json_of(&self, setup: &CamSetup, found: &StockFound<'_>) -> Value;
}

impl<K: Kernel> CamStockMaterialOps<K> for Document<K> {
    fn stock_cut(&self, setup: &CamSetup) -> StockCut {
        self.stock_found(setup).cut()
    }

    fn stock_cut_before(setup: &CamSetup) -> StockCut {
        StockCut::group(Self::word_before(setup))
    }

    fn word_before(setup: &CamSetup) -> Option<WorkMaterial> {
        match setup.stock_material {
            Some(StockMaterial::Word(word)) => Some(word),
            _ => setup.cut_as,
        }
    }

    fn given_stock(&self, given: StockMaterial) -> Result<StockMaterial, ModelError> {
        match given {
            StockMaterial::Word(word) => Ok(self.state().stock_of_word(word)),
            StockMaterial::Material(id) if self.state().material(&id).is_none() => {
                Err(invalid(format!("there is no material {id}")))
            }
            given => Ok(given),
        }
    }

    fn stock_given(&self, given: &StockMaterial) -> Option<&Material> {
        match given {
            StockMaterial::FromBody => None,
            StockMaterial::Material(id) => self.state().material(id),
            StockMaterial::Word(word) => built_in_material(material_of_word(*word)),
        }
    }

    fn stock_name(&self, given: &StockMaterial) -> Option<String> {
        self.stock_given(given).map(|m| m.name.clone())
    }

    fn stock_cut_of(&self, given: &StockMaterial) -> Option<(StockCut, String)> {
        match given {
            StockMaterial::Word(word) => {
                Some((StockCut::group(Some(*word)), word.label().to_owned()))
            }
            given => self
                .stock_given(given)
                .map(|m| (StockCut::of(m), m.name.clone())),
        }
    }

    fn cam_stock_picked(&self, setup: &CamSetup) -> Option<StockMaterial> {
        match self.stock_choice(setup)? {
            StockMaterial::FromBody => self
                .stock_from_body(setup)
                .material()
                .map(|m| StockMaterial::Material(m.id.clone())),
            picked => self.stock_given(&picked).is_some().then_some(picked),
        }
    }

    fn cam_stock_look(&self, setup: &CamSetup) -> Value {
        let Some(material) = self.stock_found(setup).material() else {
            return Value::Null;
        };
        let look = material
            .appearance
            .as_deref()
            .and_then(|id| self.appearance(id))
            .map(|look| {
                json!({"color": look.display_color(), "metalness": look.metalness,
                       "roughness": look.roughness})
            });
        json!({"id": material.id, "name": material.name, "look": look})
    }

    fn new_stock(&self, setup: &CamSetup) -> StockMaterial {
        if !matches!(self.stock_from_body(setup), StockFound::NoMaterial(_)) {
            return StockMaterial::FromBody;
        }
        self.state()
            .cam
            .setups
            .iter()
            .rev()
            .filter(|s| {
                s.bodies == setup.bodies
                    && s.stock.body() == setup.stock.body()
                    && s.nest == setup.nest
            })
            .find_map(|s| {
                self.stock_choice(s)
                    .filter(|given| *given != StockMaterial::FromBody)
            })
            .unwrap_or(StockMaterial::FromBody)
    }

    fn stock_warning_of(&self, setup: &CamSetup, found: &StockFound<'_>) -> Option<StockWarning> {
        if self.cam_on_lathe(setup) {
            return None;
        }
        let choose = |text: &str| {
            Some(StockWarning {
                text: text.to_owned(),
                help: "choose",
            })
        };
        let material = match found {
            // No body at all is the setup's own error.
            StockFound::NotGiven | StockFound::NoMaterial(0) => return None,
            StockFound::NoMaterial(1) => {
                return choose("The body has no material. Choose the stock's material.");
            }
            StockFound::NoMaterial(_) => {
                return choose("The bodies have no material. Choose the stock's material.");
            }
            StockFound::Several => {
                return choose(
                    "The bodies do not all have the same material. Choose the stock's material.",
                );
            }
            StockFound::Gone => {
                return choose(
                    "The stock's material is not in the design any more. Choose the stock's material.",
                );
            }
            StockFound::Picked(material) | StockFound::Body { material, .. } => *material,
        };
        if matches!(found, StockFound::Picked(_))
            && let Some(body) = self.stock_from_body(setup).material()
            && !StockCut::of(body).same_as(&StockCut::of(material))
        {
            return Some(StockWarning {
                text: format!(
                    "The stock is {}, but the body is {}.",
                    material.name, body.name
                ),
                help: "from_body",
            });
        }
        if found.cut().group.is_none() {
            return Some(StockWarning {
                text: format!("{} has no cutting values.", material.name),
                help: "set_values",
            });
        }
        None
    }

    fn stock_material_json(&self, setup: &CamSetup) -> Value {
        self.stock_json_of(setup, &self.stock_found(setup))
    }

    fn library_stock_json(
        &self,
        setup: &CamSetup,
        libraries: &Libraries,
        library: LibraryKind,
        id: &str,
    ) -> Result<Value, ModelError> {
        let copy = self
            .state()
            .copies_of(library, ItemKind::Material, id)
            .into_iter()
            .next();
        if let Some(material) = copy.and_then(|id| self.state().material(&id)) {
            return Ok(self.stock_json_of(setup, &StockFound::Picked(material)));
        }
        let item = libraries
            .find(Some(library), ItemKind::Material, id)
            .ok_or_else(|| invalid("The library does not have the stock's material any more."))?;
        match &item.data {
            ItemData::Material { material, .. } => {
                Ok(self.stock_json_of(setup, &StockFound::Picked(material)))
            }
            ItemData::Profile(_) => Ok(Value::Null),
        }
    }

    fn stock_json_of(&self, setup: &CamSetup, found: &StockFound<'_>) -> Value {
        let mut value = match found {
            StockFound::NotGiven => return Value::Null,
            StockFound::Picked(_) | StockFound::Gone => json!({"from": "picked"}),
            _ => json!({"from": "body"}),
        };
        // Why there is none.
        match found {
            StockFound::NoMaterial(_) => value["missing"] = json!("no_material"),
            StockFound::Several => value["missing"] = json!("several"),
            StockFound::Gone => value["missing"] = json!("gone"),
            _ => {}
        }
        if let Some(material) = found.material() {
            let cut = StockCut::of(material);
            value["id"] = json!(material.id);
            value["name"] = json!(material.name);
            value["group"] = json!(cut.group);
            value["cuts_like"] = json!(cut.group.map(WorkMaterial::label));
            value["own_numbers"] = json!(cut.own.is_some());
            value["appearance"] = json!(material.appearance);
        }
        if let StockFound::Body { body, source, .. } = found {
            let (kind, owner) = match source {
                MaterialSource::Component(c) if c.is_root() => {
                    ("design", self.state().assembly.name(*c))
                }
                MaterialSource::Component(c) => ("component", self.state().assembly.name(*c)),
                _ if setup.stock.body().is_some_and(|b| b.body == *body) => {
                    ("stock_body", self.body_name(*body))
                }
                _ => ("body", self.body_name(*body)),
            };
            value["source"] = json!(kind);
            value["owner"] = json!(owner);
        }
        // The bodies' own, beside one picked by hand.
        if matches!(found, StockFound::Picked(_))
            && let Some(body) = self.stock_from_body(setup).material()
        {
            value["body_material"] = json!({"id": body.id, "name": body.name});
        }
        if let Some(warning) = self.stock_warning_of(setup, found) {
            value["warning"] = json!(warning.text);
            value["help"] = json!(warning.help);
        }
        value
    }
}
