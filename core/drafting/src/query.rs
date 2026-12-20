// SPDX-License-Identifier: MIT
//! The store's spatial queries (mitcad#4732): pick (the nearest entity
//! within a tolerance), window (entities wholly inside a rectangle),
//! crossing (entities touching it) and the entities of a view's rectangle
//! with a level-of-detail cut for drawing.
//!
//! Every query asks each chunk's index for its candidates (the chunk is
//! passed over at once when its bounds miss the rectangle and it holds no
//! unbounded entity) and tests only those exactly, so a query never walks
//! every entity. Results come in draw order, by chunk, so that a view can
//! keep what it drew of a chunk under the chunk's token.

use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use crate::handle::Handle;
use crate::rect::{Extent, Rect};
use crate::store::{ChunkToken, DrawPos, Store, StoreItem};

/// An entity the queries can test exactly.
pub trait Spatial: StoreItem {
    /// The distance of `p` from the entity: from its nearest curve, or zero
    /// inside a filled area (a solid hatch, a text's box).
    fn distance(&self, p: P2) -> f64;

    /// Whether the entity touches the rectangle (crossing selection): a
    /// part of it inside or crossing a side.
    fn touches(&self, r: &Rect) -> bool;

    /// Whether the entity lies wholly in the rectangle (window
    /// selection). By its extent unless the entity knows better.
    fn inside(&self, r: &Rect) -> bool {
        match self.extent() {
            Extent::Rect(b) => r.contains_rect(&b),
            _ => false,
        }
    }
}

/// An entity a pick found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pick {
    pub handle: Handle,
    /// Its distance from the picked point.
    pub distance: f64,
    /// Where it is in the draw order.
    pub at: DrawPos,
}

/// The entities of one chunk that a view's rectangle shows.
#[derive(Debug)]
pub struct ViewChunk<'a, E> {
    /// The chunk's content token: what was drawn of the chunk at a scale
    /// stays valid while the token does.
    pub token: ChunkToken,
    /// The chunk's place among the store's chunks.
    pub position: usize,
    /// The entities shown, in draw order.
    pub entities: Vec<&'a Arc<E>>,
}

/// What a view's rectangle shows, by chunk in draw order.
#[derive(Debug)]
pub struct ViewQuery<'a, E> {
    /// The chunks with entities shown (chunks without any are left out).
    pub chunks: Vec<ViewChunk<'a, E>>,
    /// How many entities were left out as smaller than the view's
    /// level-of-detail size.
    pub culled: usize,
}

impl<E: StoreItem> ViewQuery<'_, E> {
    /// The entities shown, in draw order.
    pub fn handles(&self) -> Vec<Handle> {
        self.chunks
            .iter()
            .flat_map(|c| c.entities.iter().map(|e| e.handle()))
            .collect()
    }

    /// How many entities are shown.
    pub fn len(&self) -> usize {
        self.chunks.iter().map(|c| c.entities.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

/// Whether a crossing window takes an entity of this extent: wholly inside
/// by its extent, or touching by its exact test.
pub fn crosses<E: Spatial>(e: &E, extent: Extent, r: &Rect) -> bool {
    match extent {
        Extent::Rect(b) if r.contains_rect(&b) => true,
        Extent::Empty => false,
        _ => e.touches(r),
    }
}

/// Whether a view of `r` with the level-of-detail size `min_size` shows
/// an entity of this extent; None when it is culled as smaller than that.
/// An extent without size (a point) is never culled: a view draws it as a
/// dot or its figure (mitcad#4737).
pub fn shown<E: Spatial>(e: &E, extent: Extent, r: &Rect, min_size: f64) -> Option<bool> {
    match extent {
        Extent::Rect(b) => {
            if !b.intersects(r) {
                Some(false)
            } else if b.size() > 0.0 && b.size() < min_size {
                None
            } else {
                Some(true)
            }
        }
        Extent::Unbounded => Some(e.touches(r)),
        Extent::Empty => Some(false),
    }
}

impl<E: Spatial> Store<E> {
    /// The entity nearest to `p` within `tolerance`; of several as near,
    /// the topmost in the draw order.
    pub fn pick(&self, p: P2, tolerance: f64) -> Option<Pick> {
        let near = Rect::around(p, tolerance.max(0.0));
        let mut best: Option<Pick> = None;
        // From the top down, so that the first of equals found is the
        // topmost.
        for chunk in self.chunks().rev() {
            for slot in chunk.candidates(&near).into_iter().rev() {
                let Some(e) = chunk.items().get(slot as usize) else {
                    continue;
                };
                let d = e.distance(p);
                if d <= tolerance && best.is_none_or(|b| d < b.distance) {
                    best = Some(Pick {
                        handle: e.handle(),
                        distance: d,
                        at: DrawPos {
                            chunk: chunk.position() as u32,
                            slot,
                        },
                    });
                }
            }
        }
        best
    }

    /// Every entity within `tolerance` of `p`: the nearest first, of
    /// equally near ones the topmost first (for cycling through the
    /// entities under the cursor).
    pub fn pick_all(&self, p: P2, tolerance: f64) -> Vec<Pick> {
        let near = Rect::around(p, tolerance.max(0.0));
        let mut out: Vec<Pick> = Vec::new();
        for chunk in self.chunks() {
            for slot in chunk.candidates(&near) {
                let Some(e) = chunk.items().get(slot as usize) else {
                    continue;
                };
                let d = e.distance(p);
                if d <= tolerance {
                    out.push(Pick {
                        handle: e.handle(),
                        distance: d,
                        at: DrawPos {
                            chunk: chunk.position() as u32,
                            slot,
                        },
                    });
                }
            }
        }
        out.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(b.at.cmp(&a.at)));
        out
    }

    /// The entities wholly inside `r` (window selection), in draw order.
    pub fn window(&self, r: &Rect) -> Vec<Handle> {
        let mut out = Vec::new();
        for chunk in self.chunks() {
            if !chunk.bounds().is_some_and(|b| b.intersects(r)) {
                // An unbounded entity is never inside a window.
                continue;
            }
            for slot in chunk.candidates(r) {
                let Some(e) = chunk.items().get(slot as usize) else {
                    continue;
                };
                if e.inside(r) {
                    out.push(e.handle());
                }
            }
        }
        out
    }

    /// The entities touching `r` (crossing selection), in draw order.
    pub fn crossing(&self, r: &Rect) -> Vec<Handle> {
        let mut out = Vec::new();
        for chunk in self.chunks() {
            for slot in chunk.candidates(r) {
                let Some(e) = chunk.items().get(slot as usize) else {
                    continue;
                };
                if crosses(&**e, chunk.extent(slot as usize), r) {
                    out.push(e.handle());
                }
            }
        }
        out
    }

    /// The entities a view of `r` shows, by chunk in draw order: those
    /// whose extent meets `r` (the view clips them) and the unbounded ones
    /// that cross it, leaving out (and counting) bounded ones smaller than
    /// `min_size` (about a pixel at the view's scale).
    pub fn view(&self, r: &Rect, min_size: f64) -> ViewQuery<'_, E> {
        let mut chunks = Vec::new();
        let mut culled = 0;
        for chunk in self.chunks() {
            let mut entities = Vec::new();
            for slot in chunk.candidates(r) {
                let Some(e) = chunk.items().get(slot as usize) else {
                    continue;
                };
                match shown(&**e, chunk.extent(slot as usize), r, min_size) {
                    Some(true) => entities.push(e),
                    Some(false) => {}
                    None => culled += 1,
                }
            }
            if !entities.is_empty() {
                chunks.push(ViewChunk {
                    token: chunk.token(),
                    position: chunk.position(),
                    entities,
                });
            }
        }
        ViewQuery { chunks, culled }
    }
}
