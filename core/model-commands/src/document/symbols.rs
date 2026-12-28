// SPDX-License-Identifier: MIT
//! The Symbol Library in a design (mitcad#6225, `mitcad_drafting::symbols`):
//! This Design's symbols; a sketch's selection as the sketch blocks of a
//! symbol, the sketch left as it is; a symbol placed in a sketch as a
//! sketch block and an instance; and a placed symbol's block brought up to
//! the library's present form, its instances following. Each change is one
//! undo step.
//!
//! The drawings' side (a symbol placed in a drawing, updated there) is the
//! drafting crate's; the model-api joins the two.

#[allow(unused_imports)]
use crate::ops::*;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use mitcad_drafting::sketch_interop::SketchRole;
use mitcad_drafting::{Symbol, SymbolLibrary};

use super::sketch_blocks::BlockEdit;
use super::{DocState, Document, ModelError, invalid};
use crate::features::FeatureDef;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::sketch::EntityIndex;
use crate::sketch::block::{SketchBlock, SymbolOrigin, check_blocks, holds};
use crate::sketch::clipboard::copy;
use crate::sketch::dxf::DxfRole;
use crate::sketch::geometry::P2;
use crate::sketch::modify::Item;
use crate::sketch::symbol_blocks::{aligned_to, block_of_drawing, block_of_fragment};

/// A sketch's selection as a symbol's sketch blocks: its own first, then
/// those it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchSymbolForm {
    pub blocks: Vec<SketchBlock>,
    /// The texts selected, which a sketch block cannot hold.
    pub left_out: usize,
}

/// A symbol placed in a sketch.
#[derive(Debug, Clone)]
pub struct PlacedSketchSymbol {
    pub edit: BlockEdit,
    /// What of the symbol a sketch block cannot hold (texts, hatches,
    /// attributes) and was left out.
    pub left_out: usize,
}

/// A selection of a sketch that is one block instance and nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct LoneInstance {
    pub block: u32,
    /// The block's name.
    pub name: String,
    /// Where its base point is, and its turn (radians).
    pub at: P2,
    pub angle: f64,
}

/// The blocks a block holds, directly or through others, without it.
fn held(blocks: &[SketchBlock], root: u32) -> BTreeSet<u32> {
    let mut out = BTreeSet::new();
    let mut todo = vec![root];
    while let Some(id) = todo.pop() {
        let Some(b) = blocks.iter().find(|b| b.id == id) else {
            continue;
        };
        for n in b.holds() {
            if n != root && out.insert(n) {
                todo.push(n);
            }
        }
    }
    out
}

fn origin_of(library: SymbolLibrary, symbol: &Symbol) -> SymbolOrigin {
    SymbolOrigin {
        library: library.key().to_owned(),
        id: symbol.id.clone(),
        version: symbol.version,
    }
}

/// A symbol's sketch blocks, its own first, with how much of it was left
/// out: those it was made as in a sketch, else its drawing's lines, arcs
/// and points in millimeters.
fn sketch_form(symbol: &Symbol) -> Result<(Vec<SketchBlock>, usize), ModelError> {
    let (blocks, left_out) = match &symbol.sketch {
        Some(form) => {
            let blocks = serde_json::from_value::<Vec<SketchBlock>>(form.blocks.clone())
                .map_err(|_| invalid("the symbol's sketch block cannot be read"))?;
            (blocks, form.left_out)
        }
        None => {
            let (drawing, roles, left_out) = symbol.sketch_drawing();
            if drawing.entities.is_empty() {
                return Err(invalid(
                    "the symbol has nothing a sketch can hold: texts, hatches and attributes \
                     stay out of a sketch",
                ));
            }
            let roles: Vec<DxfRole> = roles
                .into_iter()
                .map(|r| match r {
                    SketchRole::Profile => DxfRole::Profile,
                    SketchRole::Construction => DxfRole::Construction,
                    SketchRole::CenterLine => DxfRole::CenterLine,
                })
                .collect();
            let (block, skipped) =
                block_of_drawing(&drawing, &roles, &symbol.name, 1).map_err(invalid)?;
            (vec![block], left_out + skipped)
        }
    };
    if blocks.is_empty() {
        return Err(invalid("the symbol's sketch block cannot be read"));
    }
    check_blocks(&blocks).map_err(invalid)?;
    Ok((blocks, left_out))
}

/// This crate's own part of the methods above.
pub(crate) trait SymbolsStateOps {
    /// A symbol's sketch blocks numbered and named for this design, its own
    /// first and marked with where it comes from; not added yet.
    fn symbol_blocks(
        &self,
        library: SymbolLibrary,
        symbol: &Symbol,
    ) -> Result<(Vec<SketchBlock>, usize), ModelError>;
}

impl SymbolsStateOps for DocState {
    fn symbol_blocks(
        &self,
        library: SymbolLibrary,
        symbol: &Symbol,
    ) -> Result<(Vec<SketchBlock>, usize), ModelError> {
        let (mut blocks, left_out) = sketch_form(symbol)?;
        let mut next = self.next_block_number() - 1;
        let numbers: BTreeMap<u32, u32> = blocks
            .iter()
            .map(|b| {
                next += 1;
                (b.id, next)
            })
            .collect();
        let mut names: BTreeSet<String> =
            self.sketch_blocks.iter().map(|b| b.name.clone()).collect();
        for (i, block) in blocks.iter_mut().enumerate() {
            block.id = numbers[&block.id];
            for n in &mut block.instances {
                n.block = numbers[&n.block];
            }
            let wanted = if i == 0 {
                symbol.name.clone()
            } else {
                block.name.clone()
            };
            block.name = if names.contains(&wanted) {
                (2..)
                    .map(|n| format!("{wanted} ({n})"))
                    .find(|n| !names.contains(n))
                    .expect("the numbers go on")
            } else {
                wanted
            };
            names.insert(block.name.clone());
            block.symbol = (i == 0).then(|| origin_of(library, symbol));
        }
        Ok((blocks, left_out))
    }
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait SymbolsCommands<K: Kernel> {
    /// This Design's symbols, in the order they were added.
    fn symbols(&self) -> &[Arc<Symbol>];

    /// Changes This Design's symbols; an undo step under `label`.
    fn set_symbols(&mut self, label: String, symbols: Vec<Arc<Symbol>>) -> Result<(), ModelError>;

    /// The block instance a selection of a sketch is, when it is one whole
    /// instance and nothing else: Export as Symbol then gives its block.
    fn lone_sketch_block(&self, sketch: FeatureUid, items: &[Item]) -> Option<LoneInstance>;

    /// A selection without the base points and base directions of block
    /// instances, which are how a sketch holds an instance and no part of
    /// what the block draws.
    fn without_instance_frames(&self, sketch: FeatureUid, items: &[Item]) -> Vec<Item>;

    /// The selection of a sketch as a symbol's sketch blocks, its base
    /// point at `base`; the sketch and the design stay as they are. None
    /// for a selection of texts alone, which a sketch block cannot hold.
    fn sketch_symbol_form(
        &self,
        sketch: FeatureUid,
        items: &[Item],
        base: P2,
        name: &str,
    ) -> Result<Option<SketchSymbolForm>, ModelError>;

    /// Places a symbol in a sketch, its base point at `at`, turned by
    /// `angle`: an instance of the design's sketch block of this version
    /// of it, which is made when the design has none.
    fn place_sketch_symbol(
        &mut self,
        sketch: FeatureUid,
        library: SymbolLibrary,
        symbol: &Symbol,
        at: P2,
        angle: f64,
    ) -> Result<PlacedSketchSymbol, ModelError>;

    /// The symbol a sketch block was placed from; None for a block of the
    /// design's own.
    fn sketch_block_symbol(&self, block: u32) -> Option<&SymbolOrigin>;

    /// Puts a library's present form of a symbol into sketch block
    /// `block`: every instance, in every sketch, follows where it is. The
    /// constraints and dimensions on geometry the new form no longer has
    /// go; how many that were, and how much of the symbol was left out.
    /// None when the block is of that version already.
    fn update_sketch_symbol(
        &mut self,
        block: u32,
        library: SymbolLibrary,
        symbol: &Symbol,
    ) -> Result<Option<(usize, usize)>, ModelError>;
}

impl<K: Kernel> SymbolsCommands<K> for Document<K> {
    fn symbols(&self) -> &[Arc<Symbol>] {
        &self.state.symbols
    }

    fn set_symbols(&mut self, label: String, symbols: Vec<Arc<Symbol>>) -> Result<(), ModelError> {
        crate::symbol_library::check_symbols(&symbols).map_err(invalid)?;
        self.apply_with(|state| {
            state.symbols = symbols;
            Ok((label, (), false))
        })
    }

    fn lone_sketch_block(&self, sketch: FeatureUid, items: &[Item]) -> Option<LoneInstance> {
        let FeatureDef::Sketch(def) = &self.feature(sketch)?.def else {
            return None;
        };
        let selected: BTreeSet<_> = items
            .iter()
            .map(|i| match i {
                Item::Entity(r) => Some(r.uid()),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let index = EntityIndex::new(&def.entities);
        let instance = def.blocks.iter().find(|b| {
            selected.is_subset(&b.members(&index))
                && b.entities
                    .values()
                    .all(|r| r.is_point() || selected.contains(&r.uid()))
        })?;
        // A block of points alone: all of them.
        if instance.entities.values().all(|r| r.is_point())
            && !instance
                .entities
                .values()
                .all(|r| selected.contains(&r.uid()))
        {
            return None;
        }
        let (at, angle, _) = instance.pose(&index)?;
        let block = self
            .state
            .sketch_blocks
            .iter()
            .find(|b| b.id == instance.block)?;
        Some(LoneInstance {
            block: block.id,
            name: block.name.clone(),
            at,
            angle,
        })
    }

    fn without_instance_frames(&self, sketch: FeatureUid, items: &[Item]) -> Vec<Item> {
        let Some(FeatureDef::Sketch(def)) = self.feature(sketch).map(|f| &f.def) else {
            return items.to_vec();
        };
        let index = EntityIndex::new(&def.entities);
        let frames: BTreeSet<_> = def
            .blocks
            .iter()
            .flat_map(|b| {
                [Some(b.base), Some(b.direction), b.tip(&index)]
                    .into_iter()
                    .flatten()
            })
            .collect();
        items
            .iter()
            .filter(|i| !matches!(i, Item::Entity(r) if frames.contains(&r.uid())))
            .cloned()
            .collect()
    }

    fn sketch_symbol_form(
        &self,
        sketch: FeatureUid,
        items: &[Item],
        base: P2,
        name: &str,
    ) -> Result<Option<SketchSymbolForm>, ModelError> {
        let entry = self
            .feature(sketch)
            .ok_or_else(|| invalid(format!("feature {sketch} does not exist")))?;
        let FeatureDef::Sketch(def) = &entry.def else {
            return Err(invalid(format!("{} is not a sketch", entry.name)));
        };
        // Linked projections where their sources are now.
        let followed = self.followed_sketch(sketch, def);
        let def = followed.as_ref().unwrap_or(def);
        let geometry: Vec<Item> = items
            .iter()
            .filter(|i| matches!(i, Item::Entity(_)))
            .cloned()
            .collect();
        let left_out = items.iter().filter(|i| matches!(i, Item::Text(_))).count();
        if geometry.is_empty() {
            return Ok(None);
        }
        let blocks = &self.state.sketch_blocks;
        let id = self.state.next_block_number();
        // One instance, its base point kept: its block as it is.
        let lone = self
            .lone_sketch_block(sketch, items)
            .filter(|l| crate::sketch::geometry::dist(l.at, base) < 1e-6)
            .and_then(|l| blocks.iter().find(|b| b.id == l.block));
        let mut root = match lone {
            Some(block) => SketchBlock {
                id,
                name: name.to_owned(),
                ..block.clone()
            },
            None => {
                let fragment = copy(def, self.parameters(), sketch, &geometry).map_err(invalid)?;
                block_of_fragment(&fragment, name, base, id).map_err(invalid)?
            }
        };
        root.symbol = None;
        let wanted: BTreeSet<u32> = root
            .holds()
            .into_iter()
            .flat_map(|n| held(blocks, n).into_iter().chain([n]))
            .collect();
        let mut out = vec![root];
        out.extend(
            blocks
                .iter()
                .filter(|b| wanted.contains(&b.id))
                .cloned()
                .map(|mut b| {
                    b.symbol = None;
                    b
                }),
        );
        // A nested block of the symbol's own name: told apart in it.
        for nested in out.iter_mut().skip(1) {
            if nested.name == name {
                nested.name = format!("{name} (2)");
            }
        }
        Ok(Some(SketchSymbolForm {
            blocks: out,
            left_out,
        }))
    }

    fn place_sketch_symbol(
        &mut self,
        sketch: FeatureUid,
        library: SymbolLibrary,
        symbol: &Symbol,
        at: P2,
        angle: f64,
    ) -> Result<PlacedSketchSymbol, ModelError> {
        let origin = origin_of(library, symbol);
        let existing = self
            .state
            .sketch_blocks
            .iter()
            .find(|b| b.symbol.as_ref() == Some(&origin))
            .map(|b| b.id);
        if let Some(id) = existing
            && let Some((open_in, _, open)) = self.state.open_block_edit()
            && open_in == sketch
            && holds(&self.state.sketch_blocks, id, open)
        {
            return Err(invalid(
                "a block cannot hold an instance of itself, nor of a block that holds it",
            ));
        }
        let mut drawn = self.drawn_sketches();
        self.apply(|state| {
            let (id, left_out) = match existing {
                Some(id) => (id, sketch_form(symbol).map_or(0, |(_, n)| n)),
                None => {
                    let (blocks, left_out) = state.symbol_blocks(library, symbol)?;
                    let id = blocks[0].id;
                    state.sketch_blocks.extend(blocks);
                    (id, left_out)
                }
            };
            let definition = state.block(id)?.clone();
            let (instance, report) =
                state.edit_sketch_in(&mut drawn, sketch, Some("insert_block"), |edit| {
                    edit.insert_block(&definition, at, angle)
                })?;
            Ok((
                format!("Add Symbol {}", symbol.name),
                PlacedSketchSymbol {
                    edit: BlockEdit {
                        sketch: Some(sketch),
                        block: id,
                        instance: Some(instance),
                        report,
                        warnings: Vec::new(),
                    },
                    left_out,
                },
            ))
        })
    }

    fn sketch_block_symbol(&self, block: u32) -> Option<&SymbolOrigin> {
        self.state
            .sketch_blocks
            .iter()
            .find(|b| b.id == block)?
            .symbol
            .as_ref()
    }

    fn update_sketch_symbol(
        &mut self,
        block: u32,
        library: SymbolLibrary,
        symbol: &Symbol,
    ) -> Result<Option<(usize, usize)>, ModelError> {
        let origin = origin_of(library, symbol);
        match self.sketch_block_symbol(block) {
            None => return Err(invalid("the block was not placed from a symbol library")),
            Some(o) if *o == origin => return Ok(None),
            Some(_) => {}
        }
        if self.state.open_block_edit().is_some() {
            return Err(invalid("finish the block being edited first"));
        }
        let mut drawn = self.drawn_sketches();
        self.apply(|state| {
            let old = state.block(block)?.clone();
            let before = held(&state.sketch_blocks, block);
            let (mut blocks, left_out) = state.symbol_blocks(library, symbol)?;
            let mut new = aligned_to(blocks.remove(0), &old);
            new.id = block;
            new.name = old.name;
            state.sketch_blocks.extend(blocks);
            if let Some(b) = state.sketch_blocks.iter_mut().find(|b| b.id == block) {
                *b = new;
            }
            let lost = state.follow_block(&mut drawn, block)?;
            // The blocks only the old form held go with it.
            loop {
                let unused: Vec<u32> = before
                    .iter()
                    .copied()
                    .filter(|b| {
                        state.sketch_blocks.iter().any(|x| x.id == *b)
                            && state.block_instance_count(*b) == 0
                    })
                    .collect();
                if unused.is_empty() {
                    break;
                }
                state.sketch_blocks.retain(|b| !unused.contains(&b.id));
            }
            check_blocks(&state.sketch_blocks).map_err(invalid)?;
            Ok((
                format!("Update {} from Library", symbol.name),
                Some((lost, left_out)),
            ))
        })
    }
}
