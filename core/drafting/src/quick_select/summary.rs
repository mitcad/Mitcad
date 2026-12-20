// SPDX-License-Identifier: MIT
//! What each chunk of a space holds (mitcad#5216): the kinds of its
//! entities and their layers, kept by the chunk's content token. Quick
//! Select and Select Similar pass over a chunk that cannot hold what they
//! look for (no entity of the type, none on the layers asked for, every
//! layer of it off, frozen or locked) without walking its entities; a
//! chunk's summary is made once, when it is first asked for, and stays
//! good until an edit gives the chunk a new token.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::store::{ChunkToken, ChunkView};

/// The summaries kept at most; past it every one is dropped and made
/// again as it is asked for.
const KEPT: usize = 1 << 16;

/// The DXF types of the entity kinds MitCad reads, in the order of their
/// bits ([`kind_bit`]); an entity of another type (an unknown one) has
/// the bit [`UNKNOWN`].
pub(crate) const TYPES: [&str; 28] = [
    "LINE",
    "LWPOLYLINE",
    "CIRCLE",
    "ARC",
    "ELLIPSE",
    "SPLINE",
    "POINT",
    "XLINE",
    "RAY",
    "TEXT",
    "MTEXT",
    "HATCH",
    "DIMENSION",
    "LEADER",
    "INSERT",
    "WIPEOUT",
    "ATTDEF",
    "SOLID",
    "TRACE",
    "IMAGE",
    "MLINE",
    "REGION",
    "TOLERANCE",
    "ARC_DIMENSION",
    "MULTILEADER",
    "ACAD_TABLE",
    "VIEWPORT",
    "PDFUNDERLAY",
];

/// The bit of an entity of a type MitCad does not read.
pub(crate) const UNKNOWN: u32 = 1 << 28;

/// The bit of an entity's kind.
pub(crate) fn kind_bit(kind: &EntityKind) -> u32 {
    let place = match kind {
        EntityKind::Line(_) => 0,
        EntityKind::Polyline(_) => 1,
        EntityKind::Circle(_) => 2,
        EntityKind::Arc(_) => 3,
        EntityKind::Ellipse(_) => 4,
        EntityKind::Spline(_) => 5,
        EntityKind::Point(_) => 6,
        EntityKind::XLine(_) => 7,
        EntityKind::Ray(_) => 8,
        EntityKind::Text(_) => 9,
        EntityKind::MText(_) => 10,
        EntityKind::Hatch(_) => 11,
        EntityKind::Dimension(_) => 12,
        EntityKind::Leader(_) => 13,
        EntityKind::Insert(_) => 14,
        EntityKind::Wipeout(_) => 15,
        EntityKind::AttDef(_) => 16,
        EntityKind::Solid(_) => 17,
        EntityKind::Trace(_) => 18,
        EntityKind::Image(_) => 19,
        EntityKind::MLine(_) => 20,
        EntityKind::Region(_) => 21,
        EntityKind::Tolerance(_) => 22,
        EntityKind::ArcDimension(_) => 23,
        EntityKind::MLeader(_) => 24,
        EntityKind::Table(_) => 25,
        EntityKind::Viewport(_) => 26,
        EntityKind::PdfUnderlay(_) => 27,
        EntityKind::Unknown(_) => return UNKNOWN,
    };
    1 << place
}

/// The bit of a DXF type, in any case: an unknown type's is [`UNKNOWN`].
pub(crate) fn type_bit(dxf_type: &str) -> u32 {
    TYPES
        .iter()
        .position(|t| t.eq_ignore_ascii_case(dxf_type))
        .map_or(UNKNOWN, |place| 1 << place)
}

/// What one chunk holds.
#[derive(Debug, Default)]
pub(crate) struct ChunkSummary {
    /// The bits of its entities' kinds.
    kinds: u32,
    /// Its entities' layers, ascending, each once.
    layers: Vec<Handle>,
}

impl ChunkSummary {
    fn of(items: &[Arc<Entity>]) -> ChunkSummary {
        let mut kinds = 0;
        let mut layers: Vec<Handle> = Vec::new();
        for e in items {
            kinds |= kind_bit(&e.kind);
            // Entities of one layer usually follow each other.
            if layers.last() != Some(&e.common.layer) {
                layers.push(e.common.layer);
            }
        }
        layers.sort_unstable();
        layers.dedup();
        ChunkSummary { kinds, layers }
    }

    /// Whether it holds an entity of one of these kinds' bits.
    pub(crate) fn has_kind(&self, bits: u32) -> bool {
        self.kinds & bits != 0
    }

    /// The bits of its entities' kinds.
    pub(crate) fn kinds(&self) -> u32 {
        self.kinds
    }

    /// Whether one of its entities is on one of these layers.
    pub(crate) fn has_layer_in(&self, layers: &HashSet<Handle>) -> bool {
        self.layers.iter().any(|l| layers.contains(l))
    }

    /// Whether every one of its entities is on one of these layers (the
    /// layers whose entities cannot be selected).
    pub(crate) fn all_layers_in(&self, layers: &HashSet<Handle>) -> bool {
        self.layers.iter().all(|l| layers.contains(l))
    }
}

fn kept() -> &'static Mutex<HashMap<ChunkToken, Arc<ChunkSummary>>> {
    static KEPT_SUMMARIES: OnceLock<Mutex<HashMap<ChunkToken, Arc<ChunkSummary>>>> =
        OnceLock::new();
    KEPT_SUMMARIES.get_or_init(Mutex::default)
}

/// A chunk's summary: the one kept under its token, or made now and kept.
pub(crate) fn summary(chunk: &ChunkView<'_, Entity>) -> Arc<ChunkSummary> {
    let token = chunk.token();
    if let Some(found) = kept()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&token)
    {
        return Arc::clone(found);
    }
    let made = Arc::new(ChunkSummary::of(chunk.items()));
    let mut summaries = kept().lock().unwrap_or_else(PoisonError::into_inner);
    if summaries.len() >= KEPT {
        summaries.clear();
    }
    summaries.insert(token, Arc::clone(&made));
    made
}
