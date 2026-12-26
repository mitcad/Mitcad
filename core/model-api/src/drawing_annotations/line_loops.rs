// SPDX-License-Identifier: MIT
//! Which of the straight lines drawn in a view lead back to themselves
//! through what their ends refer to (mitcad#6719), found for all of them in
//! one pass (mitcad#6825).
//!
//! A line's end may refer to an end of another line of the view
//! ([`Drawn::ViewLine`]), and a file may hold lines that refer to each other
//! in a loop, where nothing says where they are. A reference leads back to
//! its own line exactly when the line it is of leads there, that is when the
//! two lead to each other. [`LineLoops`] sorts the lines into such groups
//! (the strongly connected components of the lines and their references,
//! Tarjan's algorithm on a stack of its own, so that a file's long chain
//! does not run the program's out): each line and each reference is looked
//! at once, and each question after that is a look-up by id.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use mitcad_model_drawing::annotate::{Drawn, SketchItem, ViewPick};

thread_local! {
    /// [`drawn_lines_looked_at`]'s count.
    static LOOKED_AT_HERE: Cell<u64> = const { Cell::new(0) };
}

/// How many straight lines drawn in views the calling thread has looked at
/// to tell which lead back to themselves (each time counted). A draw of a
/// sheet looks at each of its lines once.
pub fn drawn_lines_looked_at() -> u64 {
    LOOKED_AT_HERE.with(Cell::get)
}

/// Counts one line looked at ([`drawn_lines_looked_at`]).
fn note_looked_at() {
    LOOKED_AT_HERE.with(|n| n.set(n.get() + 1));
}

/// The line a drawn item's reference is of.
pub(super) fn referred(pick: &ViewPick) -> Option<u32> {
    match pick.drawn {
        Some(Drawn::ViewLine { line }) => Some(line),
        _ => None,
    }
}

/// The straight lines among a view's drawn items by their ids, and which of
/// them lead to each other. Each question gets the items it was made of.
pub(super) struct LineLoops {
    /// Where each line stands among the items (the first with its id).
    places: HashMap<u32, usize>,
    /// By an item's place, the group of lines that lead to each other it is
    /// in; None for what is no line. A line in no loop is a group alone.
    groups: Vec<Option<usize>>,
    /// The ids the lines refer to, there or not.
    named: HashSet<u32>,
}

impl LineLoops {
    pub(super) fn of(items: &[SketchItem]) -> Self {
        let mut places = HashMap::with_capacity(items.len());
        let mut named = HashSet::new();
        for (i, item) in items.iter().enumerate() {
            if matches!(item, SketchItem::Line { .. }) {
                places.entry(item.id()).or_insert(i);
                named.extend(item.refs().iter().flatten().filter_map(referred));
            }
        }
        let groups = groups_of(items, &places);
        Self {
            places,
            groups,
            named,
        }
    }

    /// The straight line `id` among the items.
    pub(super) fn line<'i>(&self, items: &'i [SketchItem], id: u32) -> Option<&'i SketchItem> {
        self.places.get(&id).map(|i| &items[*i])
    }

    /// Whether the reference `pick` of the drawn item `item` leads back to
    /// that item: it is of the item itself, or of a line whose own
    /// references lead there.
    pub(super) fn leads_to(
        &self,
        items: &[SketchItem],
        item: &SketchItem,
        pick: &ViewPick,
    ) -> bool {
        let Some(line) = referred(pick) else {
            return false;
        };
        let id = item.id();
        if line == id {
            return true;
        }
        match self.places.get(&id).filter(|at| items[**at] == *item) {
            Some(at) => self
                .places
                .get(&line)
                .is_some_and(|to| self.groups[*to] == self.groups[*at]),
            // An arc, or a line other than the one with its id here: in no
            // group. Only a line that names it can lead to it, which none
            // does but in a damaged file.
            None => self.named.contains(&id) && self.walk(items, line, id),
        }
    }

    /// The first point of a drawn item whose reference leads back to the
    /// item itself, directly or through other lines (mitcad#6719): nothing
    /// says where such a point is. None for an item that has none.
    pub(super) fn leads_back(&self, items: &[SketchItem], item: &SketchItem) -> Option<usize> {
        item.refs().iter().position(|r| {
            r.as_ref()
                .is_some_and(|pick| self.leads_to(items, item, pick))
        })
    }

    /// Whether the line `from` leads to the id `to`, each line on the way
    /// looked at once.
    fn walk(&self, items: &[SketchItem], from: u32, to: u32) -> bool {
        let mut seen: HashSet<u32> = HashSet::new();
        let mut next = vec![from];
        while let Some(line) = next.pop() {
            if line == to {
                return true;
            }
            if !seen.insert(line) {
                continue;
            }
            if let Some(item) = self.line(items, line) {
                note_looked_at();
                next.extend(item.refs().iter().flatten().filter_map(referred));
            }
        }
        false
    }
}

/// The groups of the lines at `places` that lead to each other, by place.
fn groups_of(items: &[SketchItem], places: &HashMap<u32, usize>) -> Vec<Option<usize>> {
    let mut groups: Vec<Option<usize>> = vec![None; items.len()];
    // When each line was met, and the earliest met one still without a group
    // that it leads to.
    let mut met: Vec<Option<usize>> = vec![None; items.len()];
    let mut earliest: Vec<usize> = vec![0; items.len()];
    let mut count = 0;
    // The lines met and still without a group, in the order they were met.
    let mut open: Vec<usize> = Vec::new();
    // The way to the line looked at: each line, and its next reference.
    let mut way: Vec<(usize, usize)> = Vec::new();
    for (start, item) in items.iter().enumerate() {
        if met[start].is_some() || places.get(&item.id()) != Some(&start) {
            continue;
        }
        way.push((start, 0));
        while let Some((at, k)) = way.pop() {
            if k == 0 {
                note_looked_at();
                met[at] = Some(count);
                earliest[at] = count;
                count += 1;
                open.push(at);
            }
            if let Some(r) = items[at].refs().get(k) {
                way.push((at, k + 1));
                let to = r.as_ref().and_then(referred).and_then(|l| places.get(&l));
                if let Some(&to) = to {
                    match met[to] {
                        None => way.push((to, 0)),
                        Some(n) if groups[to].is_none() => earliest[at] = earliest[at].min(n),
                        Some(_) => {}
                    }
                }
                continue;
            }
            // Its references are done.
            if let Some(&(before, _)) = way.last() {
                earliest[before] = earliest[before].min(earliest[at]);
            }
            if met[at] == Some(earliest[at]) {
                while let Some(one) = open.pop() {
                    groups[one] = Some(at);
                    if one == at {
                        break;
                    }
                }
            }
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use mitcad_model_drawing::annotate::SketchPen;

    use super::super::view_sketch::{loop_message, loop_refused};
    use super::*;

    thread_local! {
        /// The end of an edge, read once: the tests refer to many.
        static END: ViewPick =
            serde_json::from_str(r#"{"body": "F2.b0", "point": "end"}"#).unwrap();
    }

    /// A reference to the end of the line `line`.
    fn end_of(line: u32) -> ViewPick {
        let mut pick = END.with(ViewPick::clone);
        pick.drawn = Some(Drawn::ViewLine { line });
        pick
    }

    /// A line whose two ends refer to the ends of the lines `to`.
    fn on_lines(id: u32, to: [Option<u32>; 2]) -> SketchItem {
        SketchItem::Line {
            id,
            from: [0.0, 0.0],
            to: [10.0, 0.0],
            pen: SketchPen::default(),
            refs: to.iter().map(|to| to.map(end_of)).collect(),
            rectangle: None,
        }
    }

    /// An arc whose centre refers to the end of the line `to`.
    fn arc_on(id: u32, to: Option<u32>) -> SketchItem {
        SketchItem::Arc {
            id,
            center: [0.0, 0.0],
            radius: 5.0,
            start: 0.0,
            end: 1.0,
            pen: SketchPen::default(),
            refs: vec![to.map(end_of), None, None],
        }
    }

    fn all_back(items: &[SketchItem]) -> Vec<Option<usize>> {
        let loops = LineLoops::of(items);
        items.iter().map(|i| loops.leads_back(items, i)).collect()
    }

    /// Whether `pick` leads to the item `id`, walked from the reference
    /// alone: what mitcad#6719 asked for each line.
    fn walked(pick: &ViewPick, id: u32, items: &[SketchItem]) -> bool {
        let mut seen = Vec::new();
        let mut next: Vec<u32> = referred(pick).into_iter().collect();
        while let Some(line) = next.pop() {
            if line == id {
                return true;
            }
            if seen.contains(&line) {
                continue;
            }
            seen.push(line);
            next.extend(
                items
                    .iter()
                    .filter(|i| i.id() == line && matches!(i, SketchItem::Line { .. }))
                    .flat_map(|i| i.refs().iter().flatten().filter_map(referred)),
            );
        }
        false
    }

    #[test]
    fn a_reference_that_leads_back_to_its_line_is_found() {
        // Itself; two lines on each other; a line on those two, which is
        // in no loop itself; a chain; a line that is gone.
        let items = [
            on_lines(1, [None, Some(1)]),
            on_lines(2, [None, Some(3)]),
            on_lines(3, [Some(7), Some(2)]),
            on_lines(4, [None, Some(2)]),
            on_lines(5, [None, Some(6)]),
            on_lines(6, [None, Some(7)]),
            on_lines(7, [None, None]),
            on_lines(8, [None, Some(9)]),
        ];
        assert_eq!(
            all_back(&items),
            [Some(1), Some(1), Some(1), None, None, None, None, None]
        );
        assert!(loop_message(&items[0], 1).starts_with("its second end refers back to itself"));
        assert!(loop_refused(&items[0], 0).starts_with("its first end would refer back"));
    }

    #[test]
    fn every_way_three_lines_and_an_arc_refer_is_answered_as_by_a_walk() {
        // Each of the lines' six ends on nothing or on one of 1 to 4, where
        // 4 is an arc (a line that is gone, for a reference), and the arc's
        // centre on each of the lines or on itself in turn.
        let to = |code: usize, end: u32| match code / 5_usize.pow(end) % 5 {
            0 => None,
            n => u32::try_from(n).ok(),
        };
        for code in 0..5_usize.pow(6) {
            let items = [
                on_lines(1, [to(code, 0), to(code, 1)]),
                on_lines(2, [to(code, 2), to(code, 3)]),
                on_lines(3, [to(code, 4), to(code, 5)]),
                arc_on(4, u32::try_from(code % 4 + 1).ok()),
            ];
            let loops = LineLoops::of(&items);
            for item in &items {
                for pick in item.refs().iter().flatten() {
                    assert_eq!(
                        loops.leads_to(&items, item, pick),
                        walked(pick, item.id(), &items),
                        "{pick:?} of {} in {items:?}",
                        item.id()
                    );
                }
            }
        }
    }

    #[test]
    fn a_long_chain_is_looked_at_once_with_the_arcs_on_its_end() {
        const N: u32 = 2000;
        // Each line on the one before, then the first on the last too; arcs
        // on the last.
        for back in [None, Some(N)] {
            let mut items: Vec<SketchItem> = (1..=N)
                .map(|i| match i {
                    1 => on_lines(1, [None, back]),
                    _ => on_lines(i, [Some(i - 1), Some(i - 1)]),
                })
                .collect();
            items.extend((N + 1..=N + 100).map(|i| arc_on(i, Some(N))));
            let before = drawn_lines_looked_at();
            let found = all_back(&items);
            assert_eq!(drawn_lines_looked_at() - before, u64::from(N));
            let (lines, arcs) = found.split_at(N as usize);
            assert_eq!(lines[0], back.map(|_| 1));
            assert!(lines[1..].iter().all(|i| *i == back.map(|_| 0)));
            assert!(arcs.iter().all(Option::is_none));
        }
    }

    #[test]
    fn an_edited_line_is_answered_by_its_own_references() {
        // 2 on 1; 1, on the model, edited onto the end of 2 or of 3.
        let items = [
            on_lines(1, [None, None]),
            on_lines(2, [Some(1), None]),
            on_lines(3, [None, None]),
        ];
        let loops = LineLoops::of(&items);
        let back = |to| loops.leads_back(&items, &on_lines(1, [None, Some(to)]));
        assert_eq!([back(1), back(2), back(3)], [Some(1), Some(1), None]);
    }
}
