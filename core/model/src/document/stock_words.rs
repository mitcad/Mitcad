// SPDX-License-Identifier: MIT
//! What a CAM setup's stock is made of (mitcad#7215, docs/cam.md, "The
//! stock's material"): the design material its Stock Material means now.
//!
//! - **From Body** is the Stock Body's material when the stock is a body that
//!   has one, else the one material of the bodies the setup machines, each
//!   resolved as the `body_material` query does ([`Document::body_material`]:
//!   its own, its component's, the root's). A body nobody gave a material
//!   counts as having none, not as steel, and different materials give none:
//!   nothing is guessed.
//! - **Picked by hand**: a material of the design or a built-in one, by its
//!   id.
//! - **A word of before** ([`StockMaterial::Word`]) means what
//!   [`Document::settled_stock`] makes of it, until the design's next edit
//!   writes that down ([`Document::settle_stock_words`]), so that opening a
//!   design and saving it as it is changes nothing.
//!
//! Only this much is the model's, since every edit settles the words; what
//! the setup says of its material and how it is cut are with CAM's commands
//! above it (`core/model-cam/src/document/cam/stock_material.rs`).

use super::{DocState, Document, MaterialSource};
use crate::cam::{CamBody, CamSetup, StockCut, StockMaterial, WorkMaterial, material_of_word};
use crate::ids::{BodyUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::material::{Material, built_in_material};

/// What a setup's Stock Material means now.
#[derive(Debug, Clone, PartialEq)]
pub enum StockFound<'a> {
    /// Not Given: a setup of before without one.
    NotGiven,
    /// A material picked by hand.
    Picked(&'a Material),
    /// The Stock Body's, or the setup's bodies', from this body.
    Body {
        material: &'a Material,
        body: BodyUid,
        source: MaterialSource,
    },
    /// From Body, and none of the bodies has a material (how many they are).
    NoMaterial(usize),
    /// From Body, and the bodies are of different materials, or some have
    /// none.
    Several,
    /// The material picked is not in the design.
    Gone,
}

impl<'a> StockFound<'a> {
    /// The material, when there is one.
    pub fn material(&self) -> Option<&'a Material> {
        match self {
            StockFound::Picked(material) | StockFound::Body { material, .. } => Some(*material),
            _ => None,
        }
    }

    /// How it is cut; without a material, as without a stock material.
    pub fn cut(&self) -> StockCut {
        self.material().map(StockCut::of).unwrap_or_default()
    }
}

impl DocState {
    /// The material a cutting group's word means here: the built-in one of
    /// [`material_of_word`], or the word itself while a material of the
    /// design that is cut otherwise has taken that one's place.
    #[doc(hidden)]
    pub fn stock_of_word(&self, word: WorkMaterial) -> StockMaterial {
        let id = material_of_word(word);
        let same = self
            .material(id)
            .is_some_and(|m| StockCut::of(m) == StockCut::group(Some(word)));
        if same {
            StockMaterial::Material(id.to_owned())
        } else {
            StockMaterial::Word(word)
        }
    }

    /// Takes a deleted material of the design out of CAM: the setups it was
    /// picked for take their body's again, and the tools lose their rows for
    /// it.
    pub(super) fn drop_cam_material(&mut self, id: &str) {
        for setup in &mut self.cam.setups {
            if setup.stock_material == Some(StockMaterial::Material(id.to_owned())) {
                setup.stock_material = Some(StockMaterial::FromBody);
            }
        }
        for machine in &mut self.cam.machines {
            for tool in &mut machine.tools.tools {
                tool.design_cutting_data.retain(|row| row.material != id);
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The bodies whose material a setup's From Body can take, each with the
    /// occurrences that place it: the ones it machines, without the Stock
    /// Body and what holds the stock (as `cam_setup_bodies` of
    /// `core/model-cam`, but a body that is gone is left out).
    fn stock_material_bodies(&self, setup: &CamSetup) -> Vec<(BodyUid, Vec<OccurrenceUid>)> {
        let placed = |b: &CamBody| {
            self.cam_path(self.body_component(b.body), &b.occurrence)
                .ok()
                .map(|path| (b.body, path))
        };
        if let Some(at) = &setup.nest {
            let nest = self.state.cam.nests.iter().find(|n| n.id == at.nest);
            return nest
                .into_iter()
                .flat_map(|nest| nest.copies_on(&at.sheet))
                .filter_map(|copy| {
                    placed(&CamBody {
                        body: copy.body,
                        occurrence: copy.occurrence.clone(),
                    })
                })
                .collect();
        }
        if !setup.bodies.is_empty() {
            return setup.bodies.iter().filter_map(placed).collect();
        }
        let left_out: Vec<_> = setup
            .fixtures
            .iter()
            .chain(setup.stock.body().iter())
            .filter_map(placed)
            .collect();
        self.instances()
            .into_iter()
            .map(|i| (i.body, i.path))
            .filter(|b| !left_out.contains(b))
            .collect()
    }

    /// The material a body was given, by itself or by a component; none when
    /// nobody gave it one.
    fn given_material(
        &self,
        body: BodyUid,
        path: &[OccurrenceUid],
    ) -> Option<(&Material, MaterialSource)> {
        let (material, source) = self.body_material(body, (!path.is_empty()).then_some(path));
        (source != MaterialSource::Default).then_some((material, source))
    }

    /// What From Body gives a setup.
    pub fn stock_from_body(&self, setup: &CamSetup) -> StockFound<'_> {
        let stock_body = setup.stock.body().and_then(|b| {
            let path = self
                .cam_path(self.body_component(b.body), &b.occurrence)
                .ok()?;
            let (material, source) = self.given_material(b.body, &path)?;
            Some(StockFound::Body {
                material,
                body: b.body,
                source,
            })
        });
        if let Some(found) = stock_body {
            return found;
        }
        let bodies = self.stock_material_bodies(setup);
        let mut found: Option<(&Material, BodyUid, MaterialSource)> = None;
        let mut without = 0;
        for (body, path) in &bodies {
            let Some((material, source)) = self.given_material(*body, path) else {
                without += 1;
                continue;
            };
            match found {
                None => found = Some((material, *body, source)),
                Some((first, ..)) if first.id != material.id => return StockFound::Several,
                Some(_) => {}
            }
        }
        match found {
            Some(_) if without > 0 => StockFound::Several,
            Some((material, body, source)) => StockFound::Body {
                material,
                body,
                source,
            },
            None => StockFound::NoMaterial(bodies.len()),
        }
    }

    /// The Stock Material a setup's word of before means: From Body when that
    /// gives a material cut by that very group without numbers of its own,
    /// else the word's material picked by hand ([`DocState::stock_of_word`]).
    /// Either way the speeds are the ones the word gave.
    #[doc(hidden)]
    pub fn settled_stock(&self, setup: &CamSetup, word: WorkMaterial) -> StockMaterial {
        let from_body = self
            .stock_from_body(setup)
            .material()
            .is_some_and(|m| StockCut::of(m) == StockCut::group(Some(word)));
        if from_body {
            StockMaterial::FromBody
        } else {
            self.state.stock_of_word(word)
        }
    }

    /// Writes down what the setups' words of before mean, as part of an edit
    /// (`next`, this design's state after it): read by the materials as they
    /// were until this edit, with the word kept as what their toolpaths were
    /// made by ([`CamSetup::cut_as`]).
    pub(super) fn settle_stock_words(&self, next: &mut DocState) {
        for setup in &mut next.cam.setups {
            let Some(StockMaterial::Word(word)) = setup.stock_material else {
                continue;
            };
            let settled = self.settled_stock(setup, word);
            if settled != StockMaterial::Word(word) {
                setup.stock_material = Some(settled);
                setup.cut_as = Some(word);
            }
        }
    }

    /// The Stock Material a setup has as it is chosen, a word of before as
    /// the choice it means.
    pub fn stock_choice(&self, setup: &CamSetup) -> Option<StockMaterial> {
        match &setup.stock_material {
            Some(StockMaterial::Word(word)) => Some(self.settled_stock(setup, *word)),
            given => given.clone(),
        }
    }

    /// The material a setup's stock is made of now.
    pub fn stock_found(&self, setup: &CamSetup) -> StockFound<'_> {
        match self.stock_choice(setup) {
            None => StockFound::NotGiven,
            Some(StockMaterial::FromBody) => self.stock_from_body(setup),
            Some(StockMaterial::Material(id)) => match self.state.material(&id) {
                Some(material) => StockFound::Picked(material),
                None => StockFound::Gone,
            },
            // A material of the design took its place: still the built-in.
            Some(StockMaterial::Word(word)) => match built_in_material(material_of_word(word)) {
                Some(material) => StockFound::Picked(material),
                None => StockFound::Gone,
            },
        }
    }
}
