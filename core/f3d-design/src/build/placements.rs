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
//!
//! Those objects of an inserted design carry its list 15 bytes before the
//! component (`03 | u32 n | n × u32`, [`inserted_numbers`]): an object
//! listing more than the occurrence's number is a path on inside it and
//! never its own (mitcad#3964). Such paths may record moves the
//! occurrence's own object does not *(a cabinet assembly: relationships
//! between a rail and parts inside two inserted designs moved the designs,
//! every path inside each by one motion, while their own objects kept
//! only their inserts; the pattern copying one kept the copied stored
//! transform)*: where all the paths inside that move after their first
//! item move the occurrence alike after an item, that is the occurrence's
//! placement after it, and a pattern's copy is where its paths inside put
//! it ([`moved_by_paths_inside`]).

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
    /// An object of an inserted design: the occurrence's number, then
    /// those of the levels inside on the paths that go on inside it
    /// ([`inserted_numbers`]); empty where the object has no such list.
    pub numbers: Vec<u32>,
}

/// The most levels an inserted design's list of numbers is read with.
const MAX_NUMBERS: u32 = 64;

/// An inserted design's list before the component (see the module
/// documentation), `03 | u32 n | n × u32`, which ends 15 bytes before the
/// component's reference at `component` *(every placement object of a
/// cabinet assembly of inserted designs, mitcad#3964)*; empty where there
/// is none.
fn inserted_numbers(d: &[u8], component: usize) -> Vec<u32> {
    let Some(end) = component.checked_sub(15) else {
        return Vec::new();
    };
    for n in 1..=MAX_NUMBERS {
        let Some(start) = end.checked_sub(5 + 4 * n as usize) else {
            break;
        };
        if d.get(start) == Some(&3) && u32_at(d, start + 1) == Some(n) {
            let numbers: Option<Vec<u32>> = (0..n as usize)
                .map(|k| u32_at(d, start + 5 + 4 * k))
                .collect();
            return numbers.unwrap_or_default();
        }
    }
    Vec::new()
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
        numbers: inserted_numbers(d, refs[k].0),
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
        // An inserted design's objects (mitcad#3964): each occurrence by
        // its number, and the paths on inside them by their numbers.
        let mut numbered: HashMap<u32, u64> = HashMap::new();
        let mut paths_inside: Vec<(Vec<u32>, Steps)> = Vec::new();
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
            } else if h.numbers.len() > 1 {
                // A path on inside an occurrence, by its list: never the
                // occurrence's own, also where it starts at its stored
                // transform (a level inside at the identity).
                paths_inside.push((h.numbers, h.steps));
            } else if let Some((occurrence, first)) = h
                .steps
                .first()
                .and_then(|(item, m)| path_less_occurrence(seg, *item, m, &stored).map(|o| (o, *m)))
            {
                if at_stored(seg, occurrence, &first) {
                    own.insert(occurrence);
                    if let [number] = h.numbers[..] {
                        numbered.insert(number, occurrence);
                    }
                } else if own.contains(&occurrence) {
                    // A path on inside it (see the module documentation).
                    continue;
                }
                out.by_occurrence.insert(occurrence, h.steps);
            }
        }
        if !paths_inside.is_empty() {
            moved_by_paths_inside(seg, &mut out.by_occurrence, &numbered, &paths_inside);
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

/// How far, cm, the placements the paths inside an occurrence give it may
/// be apart and still agree (the same to 1e-13 cm in the design read).
const AGREE: f64 = 1e-7;

/// A rigid 4 x 4 product `a · b`.
fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [[0.0; 4]; 4];
    for (r, row) in out.iter_mut().enumerate() {
        for (c, x) in row.iter_mut().enumerate() {
            *x = (0..4).map(|k| a[r][k] * b[k][c]).sum();
        }
    }
    out
}

/// The inverse of a rigid 4 x 4 transform.
fn rigid_inverse(m: &Mat4) -> Mat4 {
    let mut out = IDENTITY;
    for (r, row) in out.iter_mut().take(3).enumerate() {
        for (c, x) in row.iter_mut().take(3).enumerate() {
            *x = m[c][r];
        }
        row[3] = -(0..3).map(|k| m[k][r] * m[k][3]).sum::<f64>();
    }
    out
}

/// The placement all of `found` agree on (within [`AGREE`]); None for
/// none or where two differ.
fn agreed(found: &[Mat4]) -> Option<Mat4> {
    let first = found.first()?;
    found
        .iter()
        .all(|m| (0..3).all(|r| (0..4).all(|c| (m[r][c] - first[r][c]).abs() <= AGREE)))
        .then_some(*first)
}

/// Where the paths on inside the occurrences of inserted designs place the
/// occurrences (mitcad#3964). Their objects (an inserted design's list of
/// numbers: the occurrence's, then the levels inside) record moves that
/// the occurrence's own object does not *(a cabinet assembly: relationships
/// between parts inside two inserted designs and a rail moved the designs,
/// each path inside by one motion, and the occurrences' own objects kept
/// only their inserts)*:
///
/// - after an item the occurrence's own object has no step for, where
///   every path inside that records a move after its first item records
///   one there and all move the occurrence alike (each path's placement
///   there taken back by its first, then put on the occurrence's first
///   placement), the occurrence is placed so (not after a captured
///   position, which moves a part inside alone);
/// - a pattern's copy is where the paths inside it put it, as the levels
///   inside place each path in an occurrence of the same component that
///   an item other than a pattern made (by that occurrence's paths that
///   move, where some do: the file leaves the others, such as a
///   sub-assembly's level, at the first item, and the copy's at the copied
///   stored transform); its own object keeps where the pattern copied the
///   occurrence's stored transform to.
fn moved_by_paths_inside(
    seg: &Segment,
    by_occurrence: &mut HashMap<u64, Steps>,
    numbered: &HashMap<u32, u64>,
    paths_inside: &[(Vec<u32>, Steps)],
) {
    let copying = |item: u64| {
        seg.guid_of(item)
            .is_some_and(|g| COPYING_ITEMS.contains(&g))
    };
    let component = |o: u64| occurrence_info(seg, o).map(|i| (i.component, i.context));
    // The paths inside each occurrence that start with its first item:
    // (occurrence, the levels inside, steps).
    let mut inside: Vec<(u64, &[u32], &Steps)> = Vec::new();
    for (numbers, steps) in paths_inside {
        let Some(&o) = numbered.get(&numbers[0]) else {
            continue;
        };
        let Some(first) = by_occurrence.get(&o).and_then(|s| s.first()) else {
            continue;
        };
        if steps.first().map(|s| s.0) == Some(first.0) {
            inside.push((o, &numbers[1..], steps));
        }
    }
    let mut occurrences: Vec<u64> = inside.iter().map(|x| x.0).collect();
    occurrences.sort_unstable();
    occurrences.dedup();
    // Where the levels inside place each path in an occurrence of a
    // component (none where two such occurrences disagree).
    // By (component, its document's key) and the levels inside. Of an
    // occurrence some of whose paths inside move, only those: the others
    // are objects the file left at the first item (a sub-assembly's level,
    // a part the moves never reached), and a copy's are where the pattern
    // copied the stored transform.
    let moving: std::collections::HashSet<u64> = inside
        .iter()
        .filter(|x| x.2.len() > 1)
        .map(|x| x.0)
        .collect();
    type Levels<'a> = ((u64, Option<u64>), &'a [u32]);
    let mut local: HashMap<Levels<'_>, Option<Mat4>> = HashMap::new();
    for &(o, levels, steps) in &inside {
        let own = by_occurrence[&o][0];
        if moving.contains(&o) && steps.len() < 2 {
            continue;
        }
        let Some(key) = component(o).filter(|_| !copying(own.0)) else {
            continue;
        };
        let m = mul(&rigid_inverse(&own.1), &steps[0].1);
        local
            .entry((key, levels))
            .and_modify(|x| {
                if let Some(prev) = *x
                    && agreed(&[prev, m]).is_none()
                {
                    *x = None;
                }
            })
            .or_insert(Some(m));
    }
    for &o in &occurrences {
        let mut steps = by_occurrence[&o].clone();
        // A pattern's copy: where its paths inside put it.
        if copying(steps[0].0)
            && let Some(key) = component(o)
        {
            let found: Vec<Mat4> = inside
                .iter()
                .filter(|x| x.0 == o)
                .filter_map(|(_, levels, path)| {
                    let l = (*local.get(&(key, *levels))?)?;
                    Some(mul(&path[0].1, &rigid_inverse(&l)))
                })
                .collect();
            if let Some(m) = agreed(&found) {
                steps[0].1 = m;
            }
        }
        // The moves its own object does not record.
        let first = steps[0].1;
        let movers: Vec<&Steps> = inside
            .iter()
            .filter(|x| x.0 == o && x.2.len() > 1)
            .map(|x| x.2)
            .collect();
        if let Some(order) = movers.first() {
            for (k, &(item, _)) in order.iter().enumerate().skip(1) {
                if steps.iter().any(|s| s.0 == item) || seg.guid_of(item) == Some(SNAPSHOT) {
                    continue;
                }
                let found: Option<Vec<Mat4>> = movers
                    .iter()
                    .map(|path| {
                        let (_, at) = path.iter().find(|s| s.0 == item)?;
                        Some(mul(&mul(at, &rigid_inverse(&path[0].1)), &first))
                    })
                    .collect();
                let Some(m) = found.as_deref().and_then(agreed) else {
                    continue;
                };
                // After the last of its steps the path has before it.
                let before = &order[..k];
                let at = steps
                    .iter()
                    .rposition(|s| before.iter().any(|b| b.0 == s.0))
                    .map_or(steps.len(), |p| p + 1);
                steps.insert(at, (item, m));
            }
        }
        by_occurrence.insert(o, steps);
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
