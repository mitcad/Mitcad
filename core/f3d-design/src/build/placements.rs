// SPDX-License-Identifier: MIT
//! Where the items of the timeline put each occurrence (mitcad#81)
//! *(read from the joint test model, whose joints and captured positions
//! move its parts, and the corpus' fasteners on joints)*.
//!
//! An occurrence's placements ([`OCCURRENCE_PLACEMENTS`]): after its root
//! part the [`OCCURRENCE`]s of its path (none for an occurrence whose path
//! the item that made it gives), the component the path starts in, then
//!
//! ```text
//! u32 | u32 n | n × (u8 1 | u8 0 | ref item | u8 0 + f64[16] matrix, or u8 1)
//! ```
//!
//! The first item is the one that made the occurrence (an occurrence item,
//! a fastener, an insert), the others those that moved it (joints,
//! captured positions, rigid groups through them); each matrix is the
//! path's placement in the component after that item (the identity for
//! `u8 1`). The occurrence's own stored transform is the first one: the
//! joints after it do not change it, so the last placement is where the
//! file shows the occurrence.
//!
//! A path may go on inside a component of another document: its levels
//! there are references through that document's key between the path's
//! last occurrence (one of that component) and the component the path
//! starts in, one object per occurrence inside *(the valve servo design:
//! a joint on a part inside the inserted servo moved the servo, and the
//! file keeps the paths to each of its parts, mitcad#1892)*. Their
//! placements are those paths', not the occurrence's own: they are kept
//! apart ([`InsidePlacements`]), and an object of the occurrence's own
//! path, where the file has one, gives its placements.
//!
//! An object without a path is of the occurrence its first item made,
//! except where that item is a pattern of occurrences (mitcad#3674): the
//! pattern's record names the occurrences it copies, and each copy's
//! object has the pattern as its first item and the copy's stored
//! transform as its matrix. Such an object is the copy's, the occurrence
//! of the same component whose stored transform that matrix is *(a design
//! with two patterns, whose copies' objects otherwise replaced the copied
//! occurrences' own: their inserts and the relationship that moved one,
//! which then showed where its last copy is)*.
//!
//! Several objects without a path may name the same first item: the
//! occurrence's own and those of paths that go on inside it, to the
//! occurrences of the component of another document it places, whose
//! levels inside are not references here *(an inserted design's objects
//! list, before the component, `03 | u32 n | n × u32`: the occurrence's
//! number, then those of the levels inside; mitcad#3674)*. The occurrence's
//! own is the one whose first matrix is its stored transform (the first
//! step is the item that made it, at that transform); the others are left
//! out. Without such an object, or with several, the last one read stands.

use std::cell::OnceCell;
use std::collections::HashMap;

use super::super::classes::*;
use super::super::ir::{IDENTITY, InsidePlacements, Mat4, OccurrenceNode, PlacementStep};
use super::super::stream::{Segment, u32_at};
use super::{item_occurrence, mat4, occurrence_info, rigid_matrix};

/// Items whose records name the occurrences they copy, not the copies.
const COPYING_ITEMS: [&str; 2] = [RECTANGULAR_OCCURRENCE_PATTERN, CIRCULAR_OCCURRENCE_PATTERN];

/// How far, cm, a copy's stored transform may be from its object's
/// matrix (both are the same doubles in the designs read).
const SAME_MATRIX: f64 = 1e-9;

/// The occurrences with a stored transform: object id, component, the
/// key of the document it is of, transform. Read once, when a pattern's
/// object first asks ([`path_less_occurrence`]).
pub(super) type Stored = OnceCell<Vec<(u64, u64, Option<u64>, Mat4)>>;

/// The occurrence an object of no path is of (see the module
/// documentation): the one its first item made, or the copy an occurrence
/// pattern made whose stored transform is the step's `matrix`; None when
/// no one copy is.
pub(super) fn path_less_occurrence(
    seg: &Segment,
    item: u64,
    matrix: &Mat4,
    stored: &Stored,
) -> Option<u64> {
    let named = item_occurrence(seg, item)?;
    if !seg
        .guid_of(item)
        .is_some_and(|g| COPYING_ITEMS.contains(&g))
    {
        return Some(named);
    }
    let all = stored.get_or_init(|| {
        seg.objects_of(OCCURRENCE)
            .filter_map(|o| occurrence_info(seg, o.id))
            .filter_map(|i| {
                let m = i.matrix?;
                Some((i.object_id, i.component, i.context, mat4(&m)))
            })
            .collect()
    });
    let (_, component, context, _) = all.iter().find(|o| o.0 == named)?;
    let mut copies = all
        .iter()
        .filter(|o| o.0 != named && o.1 == *component && o.2 == *context && same(&o.3, matrix));
    let copy = copies.next()?;
    copies.next().is_none().then_some(copy.0)
}

/// Whether two placements are the same (within [`SAME_MATRIX`]).
fn same(a: &Mat4, b: &Mat4) -> bool {
    (0..3).all(|r| (0..4).all(|c| (a[r][c] - b[r][c]).abs() <= SAME_MATRIX))
}

/// Whether `matrix` is the occurrence's stored transform: an object whose
/// first step it is, is the occurrence's own (see the module
/// documentation).
fn at_stored(seg: &Segment, occurrence: u64, matrix: &Mat4) -> bool {
    occurrence_info(seg, occurrence)
        .and_then(|i| i.matrix)
        .is_some_and(|m| same(&mat4(&m), matrix))
}

/// The most steps read from one object.
const MAX_STEPS: u32 = 100_000;

/// One occurrence's placements.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct History {
    /// The occurrences of the path, from the component down; empty when
    /// the item that made the occurrence names it.
    pub path: Vec<u64>,
    /// The component the path starts in.
    pub context: u64,
    /// The levels inside a component of another document (object ids in
    /// its file), from the outermost down: the path goes on through the
    /// path's last occurrence, one of that component (mitcad#1892).
    pub inner: Vec<u64>,
    /// Each item (object id) with the path's placement after it.
    pub steps: Vec<(u64, Mat4)>,
}

/// An object's placements (see the module documentation); None when it is
/// not one (the class also holds other lists) or a level is in another
/// document.
pub(super) fn history(seg: &Segment, id: u64) -> Option<History> {
    let o = seg.object(id)?;
    let d = seg.data(o);
    let refs = seg.refs_in(d, 0, seg.main_end(o));
    let k = refs
        .iter()
        .position(|(_, r)| seg.guid_of(r.id) == Some(COMPONENT))?;
    let (_, component) = &refs[k];
    if component.context.is_some() {
        return None;
    }
    // The levels inside another document come before the component as
    // references through the document's key.
    let inner: Vec<u64> = seg
        .context_refs_in(d, 0, refs[k].0)
        .into_iter()
        .filter(|(_, r)| r.guid == OCCURRENCE)
        .map(|(_, r)| r.id)
        .collect();
    let mut path = Vec::new();
    for (_, r) in &refs[..k] {
        if seg.guid_of(r.id) == Some(OCCURRENCE) {
            if r.context.is_some() {
                return None;
            }
            path.push(r.id);
        }
    }
    // The first step: the first reference after the component whose
    // count and marker fit.
    let (first, _) = refs[k + 1..]
        .iter()
        .find(|(p, _)| *p >= 6 && d.get(p - 2..*p) == Some(&[1, 0][..]))?;
    let n = u32_at(d, first - 6)?;
    if n == 0 || n > MAX_STEPS {
        return None;
    }
    let mut steps = Vec::new();
    let mut p = *first;
    for _ in 0..n {
        if d.get(p.checked_sub(2)?..p) != Some(&[1, 0][..]) {
            return None;
        }
        let r = seg.ref_at(d, p)?;
        let (matrix, end) = match *d.get(r.end)? {
            0 => (rigid_matrix(d.get(r.end + 1..r.end + 129)?)?, r.end + 129),
            1 => (IDENTITY, r.end + 1),
            _ => return None,
        };
        steps.push((r.id, matrix));
        p = end + 2;
    }
    Some(History {
        path,
        context: component.id,
        inner,
        steps,
    })
}

/// A path's placement steps, as `History::steps`.
type Steps = Vec<(u64, Mat4)>;

/// Every occurrence's placements in the root component `root`: by path
/// where the object names it, else by the occurrence the first item made
/// (a pattern's copy, [`path_less_occurrence`]; its own object before
/// those of paths on inside it, [`at_stored`]).
/// Paths that go on inside a component of another document are kept apart,
/// by the path down to its occurrence: they are not that occurrence's own.
pub(super) struct Histories {
    by_path: HashMap<Vec<u64>, Steps>,
    by_occurrence: HashMap<u64, Steps>,
    /// By the path down to the occurrence: (the inner levels, their steps).
    inside: HashMap<Vec<u64>, Vec<(Vec<u64>, Steps)>>,
}

impl Histories {
    pub(super) fn new(seg: &Segment, root: Option<u64>) -> Self {
        let mut out = Histories {
            by_path: HashMap::new(),
            by_occurrence: HashMap::new(),
            inside: HashMap::new(),
        };
        let stored = Stored::new();
        // The occurrences whose object without a path starts at their
        // stored transform: their own, which no other replaces.
        let mut own = std::collections::HashSet::new();
        for o in seg.objects_of(OCCURRENCE_PLACEMENTS) {
            let Some(h) = history(seg, o.id) else {
                continue;
            };
            if Some(h.context) != root {
                continue;
            }
            if !h.inner.is_empty() {
                if !h.path.is_empty() {
                    out.inside
                        .entry(h.path)
                        .or_default()
                        .push((h.inner, h.steps));
                }
                continue;
            }
            if !h.path.is_empty() {
                out.by_path.insert(h.path, h.steps);
            } else if let Some((occurrence, first)) = h
                .steps
                .first()
                .and_then(|(item, m)| path_less_occurrence(seg, *item, m, &stored).map(|o| (o, *m)))
            {
                if at_stored(seg, occurrence, &first) {
                    own.insert(occurrence);
                } else if own.contains(&occurrence) {
                    // A path on inside it (see the module documentation).
                    continue;
                }
                out.by_occurrence.insert(occurrence, h.steps);
            }
        }
        out
    }

    /// Writes each node's placements (`_f3d.placements`), items by their
    /// timeline index (`index_of`). An occurrence its item names goes on
    /// its node only where the tree has one node of it.
    pub(super) fn attach(&self, nodes: &mut [OccurrenceNode], index_of: &HashMap<u64, usize>) {
        let mut count: HashMap<u64, usize> = HashMap::new();
        count_nodes(nodes, &mut count);
        let mut path = Vec::new();
        self.walk(nodes, &mut path, &count, index_of);
    }

    fn walk(
        &self,
        nodes: &mut [OccurrenceNode],
        path: &mut Vec<u64>,
        count: &HashMap<u64, usize>,
        index_of: &HashMap<u64, usize>,
    ) {
        for n in nodes {
            let Some(id) = n.f3d.as_ref().and_then(|f| f.object_id) else {
                continue;
            };
            path.push(id);
            let steps = self.by_path.get(&*path).or_else(|| {
                (count.get(&id) == Some(&1))
                    .then(|| self.by_occurrence.get(&id))
                    .flatten()
            });
            if let (Some(steps), Some(f3d)) = (steps, n.f3d.as_mut()) {
                f3d.placements = Some(placement_steps(steps, index_of));
            }
            if let (Some(inside), Some(f3d)) = (self.inside.get(&*path), n.f3d.as_mut()) {
                f3d.inside_placements = Some(
                    inside
                        .iter()
                        .map(|(inner, steps)| InsidePlacements {
                            inner: Some(inner.clone()),
                            placements: Some(placement_steps(steps, index_of)),
                            ..InsidePlacements::default()
                        })
                        .collect(),
                );
            }
            if let Some(children) = n.children.as_mut() {
                self.walk(children, path, count, index_of);
            }
            path.pop();
        }
    }
}

fn count_nodes(nodes: &[OccurrenceNode], count: &mut HashMap<u64, usize>) {
    for n in nodes {
        if let Some(id) = n.f3d.as_ref().and_then(|f| f.object_id) {
            *count.entry(id).or_default() += 1;
        }
        if let Some(children) = n.children.as_ref() {
            count_nodes(children, count);
        }
    }
}

/// Steps as the dump's, items by their timeline index (`index_of`).
fn placement_steps(steps: &[(u64, Mat4)], index_of: &HashMap<u64, usize>) -> Vec<PlacementStep> {
    steps
        .iter()
        .map(|(item, m)| PlacementStep {
            index: index_of.get(item).map(|&i| i as i64),
            object_id: Some(*item),
            transform: Some(*m),
            ..PlacementStep::default()
        })
        .collect()
}
