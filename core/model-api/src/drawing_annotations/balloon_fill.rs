// SPDX-License-Identifier: MIT
//! A parts list's missing balloons, added once (mitcad#3646, GitHub
//! mitcad/Mitcad#1240): `edit_drawing_annotation` with
//! `"add_missing_balloons": true` on a parts list, the Bill of Materials'
//! **Add Missing Balloons** in the app.
//!
//! A parts list's rows follow the design, its balloons do not: one placed
//! with the list (`"balloons": true`, mitcad#725) or by hand stays where it
//! was put, and a row added later has none. This fills the gaps of one list
//! on its own view, never on its own when the design changes:
//!
//! - its rows are its numbered items (grouped rows once, by their number);
//!   a part to buy has no body to point at and a Reference no number, so
//!   neither is missing;
//! - a balloon of its view covers the row it shows the number of, hidden
//!   or not, as the sheet resolves it (`annotate_sheet`: the first parts
//!   list of the view that lists what it picks); a broken one covers
//!   nothing;
//! - each row without one gets one, on the first straight edge of its
//!   bodies the view sees, a visible one first (as `balloons_for` chooses
//!   them), its circle in the column right of the view (`BALLOON_COLUMN`,
//!   `BALLOON_ROW`, the highest arrow first) at the first place where it
//!   covers no other balloon's circle, the new ones' included;
//! - a row whose bodies show no such edge, or whose balloon would show the
//!   number of a parts list before it on the view, gets none: the result
//!   names its item number in `unfilled`, with why.
//!
//! The balloons added are one undo step; nothing added, nothing changes.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::{
    BALLOON_COLUMN, BALLOON_ROW, Candidate, DrawingAnnotationsLocal, balloon_edge, noun,
    sheet_units,
};
use crate::ApiError;
use crate::drawing_tables::PartsList;
use crate::prelude::*;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{AnnotationType, ViewAnnotation, ViewPick};
use mitcad_model_drawing::def::Drawing;
use mitcad_model_drawing::sheet::{Group, Item};

/// The paper kept between two balloons' circles, mm.
const BALLOON_GAP: f64 = 1.0;
/// How many places down the column a new balloon may look for room.
const COLUMN_PLACES: usize = 1000;

/// Why a row of a parts list got no balloon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unfilled {
    /// Its bodies show no straight edge in the view.
    NoEdge,
    /// A balloon on its bodies would show the number of a parts list
    /// before it on the view.
    OtherList,
    /// No place in the column clear of the other balloons.
    NoRoom,
}

impl Unfilled {
    fn key(self) -> &'static str {
        match self {
            Unfilled::NoEdge => "no_edge",
            Unfilled::OtherList => "other_list",
            Unfilled::NoRoom => "no_room",
        }
    }
}

/// A balloon's circle as laid out on the sheet (sheet mm): the first whole
/// circle of its group.
fn balloon_circle(group: &Group) -> Option<(P2, f64)> {
    group.items.iter().find_map(|item| match item {
        Item::Arc {
            center,
            radius,
            start,
            end,
            ..
        } if end - start >= std::f64::consts::TAU - 1e-9 => Some((*center, *radius)),
        _ => None,
    })
}

/// Whether a circle keeps clear of the others, by [`BALLOON_GAP`].
fn clear_of(circles: &[(P2, f64)], center: P2, radius: f64) -> bool {
    circles.iter().all(|(c, r)| {
        let d = ((c[0] - center[0]).powi(2) + (c[1] - center[1]).powi(2)).sqrt();
        d >= r + radius + BALLOON_GAP
    })
}

/// The document's methods of this module, as an extension trait
/// (mitcad#777).
pub(super) trait BalloonFill<K: Kernel> {
    /// A parts list's missing balloons added on its view (`view_id` on
    /// sheet `si`) in one undo step: their ids (`balloons`) and the rows
    /// left without one (`unfilled`: `{item, reason}`).
    fn add_missing_balloons(
        &mut self,
        old: Drawing,
        si: usize,
        view_id: u32,
        id: u32,
    ) -> Result<Value, ApiError>;
}

impl<K: Kernel> BalloonFill<K> for Document<K> {
    fn add_missing_balloons(
        &mut self,
        old: Drawing,
        si: usize,
        view_id: u32,
        id: u32,
    ) -> Result<Value, ApiError> {
        let sheet = &old.sheets[si];
        let drawn = sheet.view(view_id).expect("found by its annotation");
        let table = drawn
            .annotations
            .iter()
            .find(|a| a.id == id)
            .expect("found by its id");
        if table.kind != AnnotationType::PartsList {
            return Err(ApiError(format!(
                "only a parts list adds its missing balloons, not a {}",
                noun(table.kind)
            )));
        }
        if drawn.hidden {
            return Err(ApiError(
                "the parts list's view is hidden: show it again to add balloons on it".to_owned(),
            ));
        }
        let evaluated = self.evaluate_views(&old, si);
        let view = self
            .view_at(&old, si, &evaluated, view_id)
            .map_err(ApiError)?;
        let list = self
            .parts_list_of(table, view_id, &view)
            .map_err(ApiError)?;
        // The parts lists before it on its view: a balloon there shows the
        // number of the first that lists what it picks (annotate_sheet).
        let before: Vec<PartsList> = drawn
            .annotations
            .iter()
            .take_while(|a| a.id != id)
            .filter(|a| a.kind == AnnotationType::PartsList)
            .filter_map(|a| self.parts_list_of(a, view_id, &view).ok())
            .collect();
        let assembly = self.assembly();
        let number_in = |l: &PartsList, pick: &ViewPick| {
            let (key, placement) = l.row_of(assembly, pick.body, pick.path())?;
            l.item(key, &placement)
        };
        let earlier = |pick: &ViewPick| before.iter().find_map(|l| number_in(l, pick));
        let units = sheet_units(self, &old, si).map_err(ApiError)?;
        let defaults = &old.defaults;
        // The rows its balloons cover and the room their circles take.
        let mut covered: BTreeSet<u32> = BTreeSet::new();
        let mut circles: Vec<(P2, f64)> = Vec::new();
        for balloon in drawn
            .annotations
            .iter()
            // One on a body the view alone hides is not drawn (mitcad#6258).
            .filter(|a| a.kind == AnnotationType::Balloon && !view.hides_annotation(a))
        {
            let Some(pick) = balloon.picks.first() else {
                continue;
            };
            let shown = match earlier(pick) {
                Some(n) => Some((n, false)),
                None => number_in(&list, pick).map(|n| (n, true)),
            };
            let words = shown.map_or_else(|| "?".to_owned(), |(n, _)| n.to_string());
            // Broken: neither drawn nor covering its row.
            let Ok((laid, ..)) =
                self.lay_out_annotation(balloon, &view, units, &[], Some(words.as_str()), defaults)
            else {
                continue;
            };
            if let Some(circle) = balloon_circle(&laid.group) {
                circles.push(circle);
            }
            if let Some((n, true)) = shown {
                covered.insert(n);
            }
        }
        // Each missing row's edge: by rank, a visible one before a hidden
        // one, one whose balloon shows this list's number before one that
        // would show an earlier list's; the first of a rank.
        let rows: BTreeSet<u32> = list.items.iter().map(|(_, _, n)| *n).collect();
        let candidates = self.candidates(&view);
        let mut best: BTreeMap<u32, (u8, &Candidate)> = BTreeMap::new();
        for c in &candidates {
            let Some(visible) = balloon_edge(&view, c) else {
                continue;
            };
            let Some(n) = number_in(&list, &c.pick) else {
                continue;
            };
            if covered.contains(&n) {
                continue;
            }
            let rank = 2 * u8::from(earlier(&c.pick).is_some()) + u8::from(!visible);
            if !matches!(best.get(&n), Some((r, _)) if *r <= rank) {
                best.insert(n, (rank, c));
            }
        }
        let mut unfilled: Vec<(u32, Unfilled)> = Vec::new();
        // Each row's pick, its arrow's point in the view and on the sheet.
        let mut found: Vec<(u32, ViewPick, P2, P2)> = Vec::new();
        let map = &view.placed.map;
        for n in rows.iter().filter(|n| !covered.contains(*n)) {
            match best.get(n) {
                None => unfilled.push((*n, Unfilled::NoEdge)),
                Some((rank, _)) if *rank >= 2 => unfilled.push((*n, Unfilled::OtherList)),
                Some((_, c)) => {
                    let point = c.found.seen.point();
                    found.push((*n, c.pick.clone(), point, map.at(point)));
                }
            }
        }
        // The highest arrow takes the highest free place of the column,
        // the next one a place below it.
        found.sort_by(|a, b| b.3[1].total_cmp(&a.3[1]));
        let bounds = &view.placed.bounds;
        let (low, high) = (map.at(bounds.min), map.at(bounds.max));
        let right = low[0].max(high[0]) + BALLOON_COLUMN;
        let top = low[1].max(high[1]) - BALLOON_ROW / 2.0;
        let column = right.is_finite() && top.is_finite();
        // A place's offset from the arrow: in the column, or beside the
        // arrow on a view with nothing drawn.
        let offset_at = |k: usize, tip: P2| {
            if column {
                [right - tip[0], top - BALLOON_ROW * k as f64 - tip[1]]
            } else {
                [12.0, 10.0 + BALLOON_ROW * k as f64]
            }
        };
        let first = old.next_annotation_id();
        let mut added: Vec<ViewAnnotation> = Vec::new();
        let mut next_place = 0;
        for (n, pick, at, tip) in found {
            let mut balloon = ViewAnnotation::new(
                first + added.len() as u32,
                AnnotationType::Balloon,
                vec![pick],
            );
            balloon.at = Some(at);
            balloon.text_offset = Some(offset_at(next_place, tip));
            // Laid out once for its circle's size.
            let words = n.to_string();
            let radius = self
                .lay_out_annotation(&balloon, &view, units, &[], Some(words.as_str()), defaults)
                .ok()
                .and_then(|(laid, ..)| balloon_circle(&laid.group))
                .map(|(_, radius)| radius);
            let Some(radius) = radius else {
                unfilled.push((n, Unfilled::NoRoom));
                continue;
            };
            let center = |offset: P2| [tip[0] + offset[0], tip[1] + offset[1]];
            let place = (next_place..next_place + COLUMN_PLACES)
                .find(|k| clear_of(&circles, center(offset_at(*k, tip)), radius));
            let Some(k) = place else {
                unfilled.push((n, Unfilled::NoRoom));
                continue;
            };
            let offset = offset_at(k, tip);
            balloon.text_offset = Some(offset);
            circles.push((center(offset), radius));
            next_place = k + 1;
            added.push(balloon);
        }
        unfilled.sort_by_key(|(n, _)| *n);
        let ids: Vec<u32> = added.iter().map(|a| a.id).collect();
        let unfilled: Vec<Value> = unfilled
            .iter()
            .map(|(n, why)| json!({"item": n, "reason": why.key()}))
            .collect();
        let result = json!({"drawing": old.uid, "annotation": id, "balloons": ids,
                            "unfilled": unfilled});
        if added.is_empty() {
            return Ok(result);
        }
        let label = match ids.as_slice() {
            [one] => format!("Add missing balloon {one} to {}", old.name),
            _ => format!("Add {} missing balloons to {}", ids.len(), old.name),
        };
        let mut changed = old.clone();
        let vi = changed.sheets[si].view_index(view_id).expect("found above");
        changed.sheets[si].views[vi].annotations.extend(added);
        self.set_drawing(old.uid, label, changed)?;
        Ok(result)
    }
}
