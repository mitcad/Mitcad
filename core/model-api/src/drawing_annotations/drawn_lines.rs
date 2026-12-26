// SPDX-License-Identifier: MIT
//! The straight lines drawn in a view, each found once per draw of the view
//! (mitcad#6724).
//!
//! A drawn line's end may refer to an end of another line drawn in the view
//! ([`Drawn::ViewLine`]), that line to a third, and so on. Finding a line
//! asks for the lines it refers to both for where it is drawn and for its
//! point in the model, so each line of such a chain at least doubled the
//! work of the one before it. What a line is found as is kept with the view
//! ([`LinesFound`], as long as its [`ViewAt`]), so a chain costs in
//! proportion to its length, whatever refers to its lines.
//!
//! The lines a line leads to are found before it, the furthest first
//! ([`ahead_of`]), not from within one another: a file's long chain does not
//! run the stack out. Which lines lead back to themselves is found once
//! per view too ([`LineLoops`], mitcad#6825).

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::annotate::{Drawn, SketchItem, ViewPick};

use super::line_loops::{LineLoops, referred};
use super::{DrawingAnnotationsLocal, Found, ViewAt};

thread_local! {
    /// [`drawn_lines_found`]'s count.
    static FOUND_HERE: Cell<u64> = const { Cell::new(0) };
}

/// How many times the calling thread has worked out a straight line drawn
/// in a view: where its references take it, or how the view sees it as a
/// pick (each counted; what was kept is not). A draw of a sheet works out
/// each of its lines at most once each way.
pub fn drawn_lines_found() -> u64 {
    FOUND_HERE.with(Cell::get)
}

/// Counts one line worked out ([`drawn_lines_found`]).
pub(super) fn note_found() {
    FOUND_HERE.with(|n| n.set(n.get() + 1));
}

/// What the straight lines drawn in a view are found as, each by its id.
#[derive(Default)]
pub(super) struct LinesFound {
    /// Each by its id, and which lead back to themselves: one pass over
    /// the view's lines, made when first asked.
    loops: OnceCell<LineLoops>,
    /// Each as a pick of it whole is found, or why it is not.
    whole: RefCell<HashMap<u32, Result<Found, String>>>,
    /// Each as the view draws it, or why it is drawn where it was placed.
    followed: RefCell<HashMap<u32, Result<SketchItem, String>>>,
}

/// The straight line `id` drawn in the view.
pub(super) fn line<'v>(view: &'v ViewAt<'_>, id: u32) -> Option<&'v SketchItem> {
    loops(view).line(&view.view_lines, id)
}

/// The view's lines by their ids and their loops, found once.
fn loops<'v>(view: &'v ViewAt<'_>) -> &'v LineLoops {
    view.lines_found
        .loops
        .get_or_init(|| LineLoops::of(&view.view_lines))
}

/// Whether the reference `pick` of an item drawn in the view leads back to
/// the item itself (mitcad#6719).
pub(super) fn leads_to(view: &ViewAt<'_>, item: &SketchItem, pick: &ViewPick) -> bool {
    loops(view).leads_to(&view.view_lines, item, pick)
}

/// The first point of an item drawn in the view whose reference leads back
/// to the item itself (mitcad#6719), if any.
pub(super) fn leads_back(view: &ViewAt<'_>, item: &SketchItem) -> Option<usize> {
    loops(view).leads_back(&view.view_lines, item)
}

/// A drawn item as the view draws it now, or why it is drawn where it was
/// placed (`drawn_followed`): one of the view's own lines worked out once.
pub(super) fn followed<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    item: &SketchItem,
) -> Result<SketchItem, String> {
    let id = item.id();
    // An arc, which nothing refers to, or an item edited since.
    if line(view, id) != Some(item) {
        return doc.drawn_followed(view, item);
    }
    let kept = view.lines_found.followed.borrow().get(&id).cloned();
    if let Some(kept) = kept {
        return kept;
    }
    let now = doc.drawn_followed(view, item);
    view.lines_found
        .followed
        .borrow_mut()
        .insert(id, now.clone());
    now
}

/// How the view sees the line `id` drawn in it, picked whole by `pick`,
/// worked out once; the lines it leads to first.
pub(super) fn found<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    pick: &ViewPick,
    id: u32,
) -> Result<Found, String> {
    let whole = &view.lines_found.whole;
    let kept = whole.borrow().get(&id).cloned();
    if let Some(kept) = kept {
        return kept;
    }
    // Of the pick only the line it names is asked for.
    let work_out = |line: u32| {
        note_found();
        let now = doc.work_out_drawn(view, pick, Drawn::ViewLine { line });
        whole.borrow_mut().insert(line, now.clone());
        now
    };
    let ahead = ahead_of(id, |l| line(view, l), |l| whole.borrow().contains_key(&l));
    for other in ahead {
        // Kept, with why when it is not found.
        let _ = work_out(other);
    }
    work_out(id)
}

/// The lines the line `id` leads to through its references and theirs, but
/// those `known`: each once and after every line it refers to itself. Lines
/// that refer to each other in a loop come once too, in some order.
fn ahead_of<'l>(
    id: u32,
    line_of: impl Fn(u32) -> Option<&'l SketchItem>,
    known: impl Fn(u32) -> bool,
) -> Vec<u32> {
    let mut out = Vec::new();
    let mut seen: HashSet<u32> = HashSet::new();
    // Each line, and whether those it refers to are done.
    let mut next = vec![(id, false)];
    while let Some((at, done)) = next.pop() {
        if done {
            if at != id {
                out.push(at);
            }
            continue;
        }
        if known(at) || !seen.insert(at) {
            continue;
        }
        next.push((at, true));
        if let Some(item) = line_of(at) {
            next.extend(
                item.refs()
                    .iter()
                    .flatten()
                    .filter_map(referred)
                    .map(|l| (l, false)),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use mitcad_model_drawing::annotate::SketchPen;

    use super::*;

    /// A line whose two ends refer to the ends of the lines `to`.
    fn on_lines(id: u32, to: [Option<u32>; 2]) -> SketchItem {
        let refs = to
            .iter()
            .map(|to| {
                to.map(|line| {
                    serde_json::from_value(serde_json::json!({"body": "F2.b0", "point": "end",
                        "drawn": {"kind": "view_line", "line": line}}))
                    .unwrap()
                })
            })
            .collect();
        SketchItem::Line {
            id,
            from: [0.0, 0.0],
            to: [10.0, 0.0],
            pen: SketchPen::default(),
            refs,
            rectangle: None,
        }
    }

    fn ahead(id: u32, items: &[SketchItem], known: &[u32]) -> Vec<u32> {
        ahead_of(
            id,
            |l| items.iter().find(|i| i.id() == l),
            |l| known.contains(&l),
        )
    }

    #[test]
    fn the_lines_a_line_leads_to_come_before_it_each_once() {
        // 4 on 3 and 2, 3 on 2 and 1, 2 on 1 twice; 1 on the model.
        let items = [
            on_lines(1, [None, None]),
            on_lines(2, [Some(1), Some(1)]),
            on_lines(3, [Some(2), Some(1)]),
            on_lines(4, [Some(3), Some(2)]),
        ];
        assert_eq!(ahead(4, &items, &[]), [1, 2, 3]);
        assert_eq!(ahead(4, &items, &[2]), [1, 3]);
        assert_eq!(ahead(4, &items, &[3, 2]), [0u32; 0]);
        assert_eq!(ahead(1, &items, &[]), [0u32; 0]);
    }

    #[test]
    fn a_long_chain_and_a_loop_end() {
        // Each line on the next one: the last is found first.
        const N: u32 = 2000;
        let chain: Vec<SketchItem> = (0..N)
            .map(|i| on_lines(i, [Some(i + 1), Some(i + 1)]))
            .collect();
        let order = ahead_of(0, |l| chain.get(l as usize), |_| false);
        // The line N is gone: asked for once all the same.
        assert_eq!(order, (1..=N).rev().collect::<Vec<u32>>());
        // Two on each other, one on itself.
        let items = [
            on_lines(1, [Some(2), None]),
            on_lines(2, [Some(1), Some(3)]),
            on_lines(3, [None, Some(3)]),
        ];
        assert_eq!(ahead(1, &items, &[]), [3, 2]);
        assert_eq!(ahead(3, &items, &[]), [0u32; 0]);
    }
}
