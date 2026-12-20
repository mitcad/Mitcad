// SPDX-License-Identifier: MIT
//! The renderer's annotational dimensional constraints (mitcad#4753): each
//! drawn as the dimension it is styled as
//! ([`crate::constraint::marks::dimension_entity`]), with its dimension
//! style, by the sheets' dimension drawing, into a tile of their own after
//! the chunks' tiles: a view draws it, and a plot plots it. The dynamic
//! ones and the geometric constraints' symbols are the view's own marks
//! (`drafting_view`'s `constraints`), never in a tile and never plotted.
//!
//! The tile's token (mitcad#5132) is [`CONSTRAINTS_TOKEN`] and a number
//! that changes only when the space's annotational constraints, or what
//! they measure, change ([`crate::constraint::marks::drawn_annotational`]):
//! a view that holds the tile (names its token among those it holds) is
//! sent the token alone, as for a chunk.

use super::{Affine, Inherit, Renderer, Tile, TileBuilder};

/// The beginning of the annotational constraints' tile's token, which no
/// chunk's token has (theirs are numbers).
pub const CONSTRAINTS_TOKEN: &str = "constraints";

/// The annotational constraints' tile's token of a number.
pub fn constraints_token(number: u64) -> String {
    format!("{CONSTRAINTS_TOKEN}-{number}")
}

impl Renderer<'_> {
    /// The annotational dimensional constraints the window shows: their
    /// tile's token, and the tile at `position` among the tiles unless the
    /// asker holds it (its token among `held`); None when there are none.
    pub(super) fn constraints_tile(
        &self,
        position: usize,
        held: &[String],
    ) -> Option<(String, Option<Tile>)> {
        let (number, entities) = crate::constraint::marks::drawn_annotational(
            self.drafting,
            &self.space,
            &self.spec.window,
        );
        if entities.is_empty() {
            return None;
        }
        let token = constraints_token(number);
        if held.contains(&token) {
            return Some((token, None));
        }
        let mut out = TileBuilder::default();
        for entity in &entities {
            out.entities += 1;
            self.entity(entity, &Affine::IDENTITY, &Inherit::TOP, 0, &mut out);
        }
        let tile = Tile {
            token: token.clone(),
            position,
            entities: out.entities,
            groups: out.groups.into_iter().filter(|g| !g.is_empty()).collect(),
        };
        Some((token, Some(tile)))
    }
}
