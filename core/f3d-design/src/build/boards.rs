// SPDX-License-Identifier: MIT
//! Electronics boards (mitcad#3002).
//!
//! A board item (`PCBFeature`, [`PCB_FEATURE`]) has no item tail of its
//! own. Its record names first the board's own extrusion: an
//! `ExtrudeFeature` object that no timeline item lists, with an extrusion's
//! full record (the profile of the board's outline sketch, the board's
//! thickness as its distance, a new body) and the item tail the history
//! numbers the board's operation by (a reported board: `Board`, 1.20 mm).
//! The decoder gives the item as that extrusion, at the item's place in the
//! timeline, so that the import replays the board as the extrusion it is;
//! its outline sketch, whose feature no timeline item lists either, comes
//! as a sketch item of its own before it, as a loose sketch does
//! (mitcad#2493). Unlike such a sketch it has a sketch feature, whose plane
//! input places it (`Builder::loose_feature`, mitcad#3162). The packages
//! the board places are other objects of the record (their positions on
//! the board), not bodies of the board.

use std::collections::HashMap;

use super::super::classes::*;
use super::super::decode::{self, TimelineEntry};
use super::super::stream::Segment;

/// The board's extrusion of item `it` when it is a board item whose record
/// names one with an item tail: a timeline entry of its own at the item's
/// place.
pub(super) fn board_extrusion(seg: &Segment, it: &TimelineEntry) -> Option<TimelineEntry> {
    if it.class != PCB_FEATURE {
        return None;
    }
    let o = seg.object(it.id)?;
    let id = seg
        .ref_ids(seg.data(o))
        .into_iter()
        .find(|&r| seg.guid_of(r) == Some(EXTRUDE))?;
    let e = seg.object(id)?;
    let tail = decode::feature_tail(seg, e)?;
    Some(TimelineEntry {
        pos: it.pos,
        id,
        class: EXTRUDE.to_owned(),
        class_version: seg.version(e).unwrap_or(0),
        type_name: Some("ExtrudeFeature"),
        name: Some(tail.display_name()),
        extrude: decode::extrude_fields(seg, e),
        tail: Some(tail),
    })
}

/// The timeline with each board item given as its extrusion, and the board
/// items by their extrusions' ids.
pub(super) fn with_boards(
    seg: &Segment,
    items: &[TimelineEntry],
) -> (Vec<TimelineEntry>, HashMap<u64, u64>) {
    let mut boards = HashMap::new();
    let out = items
        .iter()
        .map(|it| match board_extrusion(seg, it) {
            Some(board) => {
                boards.insert(board.id, it.id);
                board
            }
            None => it.clone(),
        })
        .collect();
    (out, boards)
}
