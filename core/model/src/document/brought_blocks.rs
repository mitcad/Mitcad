// SPDX-License-Identifier: MIT
//! Sketch blocks that come from another design (mitcad#6935), by a paste or
//! with a copied component: both become this design's one way
//! ([`DocState::bring_blocks`]). The commands on a design's own blocks are
//! above the model (`mitcad_model_commands`, `document/sketch_blocks.rs`).

use std::collections::{BTreeMap, BTreeSet};

use super::DocState;
use crate::features::FeatureDef;
use crate::material::numbered_from;
use crate::sketch::block::SketchBlock;

impl DocState {
    /// The number of the next block made: one past every block's and every
    /// one an instance in a sketch names. A design saved before mitcad#6935
    /// may have an instance of a block it does not have (a component copied
    /// from another design without its blocks): a new block must not take
    /// that number, or its edits would change that sketch.
    #[doc(hidden)]
    pub fn next_block_number(&self) -> u32 {
        let named = self.features.iter().filter_map(|f| match &f.def {
            FeatureDef::Sketch(def) => def.blocks.iter().map(|b| b.block).max(),
            _ => None,
        });
        let blocks = self.sketch_blocks.iter().map(|b| b.id);
        blocks.chain(named).max().unwrap_or(0) + 1
    }

    /// Blocks of another design (`brought`, with those they hold) as this
    /// one's: a block equal to one here, by its content and its name (or a
    /// number added to that when it was brought before), is that block;
    /// any other takes a free number, and a free name when its own is
    /// taken. A block that holds one that is not among them is left out.
    /// Returns the brought blocks' numbers here, and the blocks to add,
    /// numbered for this design.
    #[doc(hidden)]
    pub fn bring_blocks(&self, brought: &[SketchBlock]) -> (BTreeMap<u32, u32>, Vec<SketchBlock>) {
        let mut numbers: BTreeMap<u32, u32> = BTreeMap::new();
        let mut added: Vec<SketchBlock> = Vec::new();
        let mut next = self.next_block_number();
        // Blocks without nested ones first, so that those that hold them see
        // their numbers.
        let mut todo: Vec<&SketchBlock> = brought.iter().collect();
        loop {
            let before = todo.len();
            let mut rest = Vec::new();
            for block in todo {
                if !block.holds().iter().all(|n| numbers.contains_key(n)) {
                    rest.push(block);
                    continue;
                }
                let mut copy = block.clone();
                for nested in &mut copy.instances {
                    nested.block = numbers[&nested.block];
                }
                let here = || self.sketch_blocks.iter().chain(&added);
                let same = here().find(|b| {
                    numbered_from(&b.name, &copy.name)
                        && b.content == copy.content
                        && b.holds() == copy.holds()
                });
                if let Some(same) = same {
                    numbers.insert(block.id, same.id);
                    continue;
                }
                let mut names: BTreeSet<String> = here().map(|b| b.name.clone()).collect();
                copy.name = crate::exchange::unique_name(&copy.name, &mut names);
                copy.id = next;
                next += 1;
                numbers.insert(block.id, copy.id);
                added.push(copy);
            }
            if rest.is_empty() || rest.len() == before {
                return (numbers, added);
            }
            todo = rest;
        }
    }

    /// How many instances of block `id` there are, in sketches and in
    /// other blocks.
    #[doc(hidden)]
    pub fn block_instance_count(&self, id: u32) -> usize {
        let in_sketches: usize = self
            .features
            .iter()
            .filter_map(|f| match &f.def {
                FeatureDef::Sketch(def) => {
                    Some(def.blocks.iter().filter(|b| b.block == id).count())
                }
                _ => None,
            })
            .sum();
        let in_blocks: usize = self
            .sketch_blocks
            .iter()
            .map(|b| b.instances.iter().filter(|i| i.block == id).count())
            .sum();
        in_sketches + in_blocks
    }
}
