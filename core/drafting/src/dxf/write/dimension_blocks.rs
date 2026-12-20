// SPDX-License-Identifier: MIT
//! The `*D` blocks of the dimensions that have none (mitcad#4745,
//! mitcad#4748): a DXF dimension names the anonymous block of its drawn
//! lines, arrows and text, which other programs show it by. A dimension
//! made or edited in MitCad has none (its picture is laid out when it is
//! drawn, [`layout::drawn`]); the writer lays it out once more and writes
//! that picture as a block of its own: the lines, arcs, arrowheads
//! (`SOLID`) and texts on layer `0`, their color, line type and line
//! weight by block, so that they take the dimension's. An annotative
//! dimension gets one more for each of its scales that has none, drawn at
//! that scale and named by the scale's context data. A paper space's
//! dimension's block is in the drawing's unit, as its paper space is
//! written. Without a layout installed (the drafting alone) nothing is
//! made and a dimension without a block is written without one.

use std::collections::HashSet;

use super::{W, g, gh, gi, gp};
use crate::dimension::layout;
use crate::dimension::style::{DimVars, dimension_of};
use crate::entity::{Color, Common, Entity, LinetypeRef, Lineweight};
use crate::handle::Handle;
use crate::space::SpaceId;
use crate::transform::Similarity;

/// A dimension's block made by the writer.
#[derive(Clone, Debug)]
pub(super) struct DimBlock {
    pub(super) name: String,
    pub(super) record: Handle,
    pub(super) begin: Handle,
    pub(super) end: Handle,
    pub(super) entities: Vec<Entity>,
}

/// What a dimension's block is made for: the dimension's own (None) or
/// one representation's of an annotative dimension (its index).
pub(super) type DimBlockKey = (Handle, Option<usize>);

impl W<'_> {
    /// Makes the blocks of the dimensions without one: of the model
    /// space, the paper spaces and the blocks.
    pub(super) fn plan_dimension_blocks(&mut self) {
        if layout::installed().is_none() {
            return;
        }
        let d = self.d;
        let mut names: HashSet<String> = d
            .tables
            .blocks
            .iter()
            .map(|b| b.name.to_ascii_uppercase())
            .collect();
        let mut next = 1usize;
        let mut work: Vec<(SpaceId, &Entity, f64)> = Vec::new();
        for e in d.model.iter() {
            work.push((SpaceId::Model, &**e, 1.0));
        }
        for (key, store) in &d.papers {
            for e in store.iter() {
                work.push((SpaceId::Paper(key.clone()), &**e, self.paper_scale));
            }
        }
        for b in d.tables.blocks.iter() {
            for e in b.entities.iter() {
                work.push((SpaceId::Model, &**e, 1.0));
            }
        }
        for (space, e, scale) in work {
            // A dimension left out (a dropped constraint group's).
            if self.dropped.contains(&e.handle) {
                continue;
            }
            let Some(dim) = dimension_of(&e.kind) else {
                continue;
            };
            if dim.block.is_none() {
                self.make_dim_block(&space, e, None, scale, &mut names, &mut next);
            }
            let reps: Vec<(usize, f64, Option<[f64; 2]>)> = e
                .common
                .annotative
                .as_deref()
                .map(|a| {
                    a.scales
                        .iter()
                        .enumerate()
                        .filter(|(_, r)| r.block.is_none())
                        // Moved apart: its picture with it (the first is
                        // where the dimension is).
                        .map(|(i, r)| (i, r.scale.factor(), r.offset.filter(|_| i > 0)))
                        .collect()
                })
                .unwrap_or_default();
            for (i, factor, offset) in reps {
                if let Some(made) =
                    self.make_dim_block(&space, e, Some((i, factor)), scale, &mut names, &mut next)
                    && let Some(by) = offset
                {
                    let shift = Similarity::translation([by[0] * scale, by[1] * scale]);
                    for x in &mut self.dim_blocks[made].entities {
                        x.transform(&shift, false);
                    }
                }
            }
        }
    }

    /// Lays out a dimension (`rep`: one representation's index and scale
    /// factor) and keeps its picture as a new block; its index among the
    /// blocks made, None when it is not drawn.
    fn make_dim_block(
        &mut self,
        space: &SpaceId,
        e: &Entity,
        rep: Option<(usize, f64)>,
        scale: f64,
        names: &mut HashSet<String>,
        next: &mut usize,
    ) -> Option<usize> {
        let d = self.d;
        let drawn = layout::drawn(d, space, e, rep.map(|(_, f)| f))?;
        let vars = DimVars::of_entity(d, e)?;
        let layer = d
            .tables
            .layers
            .by_name("0")
            .map_or(d.tables.current_layer, |l| l.handle);
        let common = Common {
            color: Color::ByBlock,
            linetype: LinetypeRef::ByBlock,
            lineweight: Lineweight::ByBlock,
            ..Common::on(layer)
        };
        let to_file = Similarity::scaling([0.0, 0.0], scale);
        let mut entities = Vec::new();
        for kind in drawn.entities(vars.text_style) {
            let mut x = Entity::new(self.handle(), common.clone(), kind);
            if scale != 1.0 {
                x.transform(&to_file, false);
            }
            entities.push(x);
        }
        let name = loop {
            let name = format!("*D{next}");
            *next += 1;
            if names.insert(name.to_ascii_uppercase()) {
                break name;
            }
        };
        let block = DimBlock {
            name,
            record: self.handle(),
            begin: self.handle(),
            end: self.handle(),
            entities,
        };
        let i = self.dim_blocks.len();
        self.dim_blocks.push(block);
        self.dim_block_of.insert((e.handle, rep.map(|(r, _)| r)), i);
        Some(i)
    }

    /// The name of the block made for a dimension's own picture (`rep`
    /// None) or one representation's.
    pub(super) fn made_dim_block(&self, entity: Handle, rep: Option<usize>) -> Option<String> {
        self.dim_block_of
            .get(&(entity, rep))
            .map(|i| self.dim_blocks[*i].name.clone())
    }

    /// The blocks made, each with its begin, entities and end.
    pub(super) fn dim_blocks_out(&mut self) {
        let blocks = self.dim_blocks.clone();
        for b in &blocks {
            let mut groups = vec![
                gh(330, b.record),
                g(100, "AcDbEntity"),
                g(8, "0"),
                g(100, "AcDbBlockBegin"),
                g(2, b.name.clone()),
                gi(70, 1),
            ];
            gp(&mut groups, 10, [0.0, 0.0]);
            groups.push(g(3, b.name.clone()));
            groups.push(g(1, ""));
            self.pair(0, "BLOCK");
            self.pair(5, &b.begin.hex());
            self.groups(&groups);
            for e in &b.entities {
                self.entity(e, b.record, false);
            }
            self.layout_block_end(b.end, b.record, false);
        }
    }

    /// The made blocks' records: handle, name.
    pub(super) fn dim_block_records(&self) -> Vec<(Handle, String)> {
        self.dim_blocks
            .iter()
            .map(|b| (b.record, b.name.clone()))
            .collect()
    }
}
