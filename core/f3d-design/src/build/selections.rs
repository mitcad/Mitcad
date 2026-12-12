// SPDX-License-Identifier: MIT
//! Selections of combines, splits, patterns, mirrors and holes
//! (mitcad#67) *(read from the reference models, whose dumps name the same
//! inputs, and checked on the corpus' items)*.
//!
//! A selection is a list input ([`BODY_INPUT`]: `u32 n | n refs` after
//! its root part) of body inputs ([`BODY_REF`], named by recipes and by
//! the items that made the bodies: `producers.rs`, mitcad#96), face
//! and edge inputs ([`FACE_REF`]) and entity inputs ([`ENTITY_REF`]),
//! whose target is a feature (a pattern's or mirror's features), an origin
//! or construction plane or axis, or a sketch entity.
//!
//! - Combine: after the root part `u32 operation (0 join, 1 cut, 2
//!   intersect) | u32 r | r refs | u8 keep tools | u8 | u32 1 | ref | u32
//!   | u32 0 | u32 n | n tool selections | u64 0 | u32 m | m body records
//!   (the bodies it consumes; none when the tools are kept) | u32 1 | ref
//!   target selection` (one body input per selection; the operation, the
//!   kept tools and the lists agree in every combine of the corpora, class
//!   version 1). The `r` references are body removals
//!   (`RemoveBodyFeature`) that consume tools of other components instead
//!   of the body records (mitcad#104: one combine of the corpora, `r` 0 in
//!   all others).
//! - Split body: `u8 extend tool | u32 1 | ref | u32 | u32 0 | u32 1 | ref
//!   tool selection | u32 0 | u32 m | m body records (the pieces it makes)
//!   | u32 0 | u32 1 | ref selection of the split bodies`. The tool selection
//!   may hold several tools (`splittingTools`).
//! - Patterns and mirrors: the first selection of the input list holds the
//!   objects; a mirror's second its plane; a pattern's axis or directions
//!   are direction inputs ([`DIRECTION_INPUT`]) naming an axis, an edge or
//!   a face, with the line they store (mitcad#96). After the item's root
//!   part and its first two references, `u32 0 | u32 n | n` body records:
//!   the new bodies it makes (a mirror of bodies that makes none joins
//!   them with their images, mitcad#96).
//! - Hole: its points are key point inputs ([`KEY_POINT`]: points in the
//!   component, cm); a byte after the root part is 1 for a hole through
//!   all (the second in class version 4, the sixth in version 7, from two
//!   designs only; the seventh in the others); the type follows from its
//!   parameters (counterbore or countersink sizes).

use serde_json::{Map, Value, json};

use super::super::classes::*;
use super::super::decode::TimelineEntry;
use super::super::ir::*;
use super::super::recipe;
use super::super::stream::{Segment, f64s_at, u32_at};
use super::joints::key_point;
use super::{Builder, edge_input, face_input, json_value};

/// A direction input ([`DIRECTION_INPUT`]) as a line: its point (cm) and
/// unit direction, both in the component. A construction axis' input
/// stores its direction times its length (code 7), so the direction is
/// normalised (mitcad#96).
fn direction_line(seg: &Segment, id: u64) -> Option<(Vec3, Vec3)> {
    if seg.guid_of(id) != Some(DIRECTION_INPUT) {
        return None;
    }
    let d = seg.data_of(id);
    let p = seg.root_part(d)?.end;
    let v = f64s_at(d, p + 4, 6)?;
    if !v.iter().all(|x| x.is_finite()) {
        return None;
    }
    let len = (v[3] * v[3] + v[4] * v[4] + v[5] * v[5]).sqrt();
    (len > 1e-9).then(|| ([v[0], v[1], v[2]], [v[3] / len, v[4] / len, v[5] / len]))
}

/// The end of a reference at `p`, resolving or not (a deleted object).
fn ref_end(seg: &Segment, d: &[u8], p: usize) -> Option<usize> {
    if let Some(r) = seg.ref_at(d, p) {
        return Some(r.end);
    }
    let q = p + 9 + if seg.long_refs { 40 } else { 0 };
    (*d.get(p)? == 1 && d.get(q..q + 2)? == [0, 0]).then_some(q + 2)
}

/// `u32 n | n refs` at `p`: the ids (`None` for one that does not
/// resolve) and the end.
fn ref_list(seg: &Segment, d: &[u8], p: usize) -> Option<(Vec<Option<u64>>, usize)> {
    let n = u32_at(d, p)?;
    if n > 10_000 {
        return None;
    }
    let mut q = p + 4;
    let mut out = Vec::new();
    for _ in 0..n {
        out.push(seg.ref_at(d, q).map(|r| r.id));
        q = ref_end(seg, d, q)?;
    }
    Some((out, q))
}

/// The tools, consumed body records and target of a combine, or the tool,
/// records and split bodies of a split, from `p` (the tools' list).
struct Lists {
    first: Vec<Option<u64>>,
    records: Vec<Option<u64>>,
    last: Vec<Option<u64>>,
}

/// The three lists from `p`, with `before` bytes before the records' list
/// and `after` bytes after it.
fn lists_at(seg: &Segment, d: &[u8], p: usize, before: usize, after: usize) -> Option<Lists> {
    let (first, q) = ref_list(seg, d, p)?;
    let (records, q) = ref_list(seg, d, q + before)?;
    let (last, _) = ref_list(seg, d, q + after)?;
    Some(Lists {
        first,
        records,
        last,
    })
}

impl Builder<'_> {
    /// The selections ([`BODY_INPUT`]) among an item's inputs, in order.
    fn selections(&self, it: &TimelineEntry) -> Vec<u64> {
        self.item_inputs(it)
            .into_iter()
            .filter(|&i| self.seg.guid_of(i) == Some(BODY_INPUT))
            .collect()
    }

    /// A member of a selection as a reference: a body, face or edge by its
    /// names, a feature, a plane or axis, or a sketch entity.
    fn member(&self, m: u64) -> Option<Reference> {
        let seg = self.seg;
        match seg.guid_of(m)? {
            BODY_REF => self.body_input(m),
            FACE_REF => match recipe::of_input(seg, m)?.kind.as_str() {
                "edge" => edge_input(seg, m),
                _ => face_input(seg, m),
            },
            ENTITY_REF => {
                // A sketch curve or point by its tags, without a target
                // object (mitcad#1808: a split's tool curves), as
                // [`Builder::entity_target`] takes one.
                let Some(target) = super::decode::target_id(seg, m) else {
                    return self.input_entity(m);
                };
                if self.pos_of.contains_key(&target) {
                    return Some(self.feature_ref(target));
                }
                // The base feature inside a paste of bodies or a derive
                // stands for its item (mitcad#641).
                if let Some(&item) = self.sub_item.get(&target) {
                    return Some(self.feature_ref(item));
                }
                self.entity_target(m)
            }
            _ => None,
        }
    }

    /// Every member of a selection; `None` unless all are known.
    pub(super) fn members(&self, selection: u64) -> Option<Vec<Reference>> {
        self.input_list(selection)?
            .into_iter()
            .map(|m| self.member(m))
            .collect()
    }

    /// The members of a selection as bodies; `None` unless all are.
    fn bodies_of(&self, selection: Option<u64>) -> Option<Vec<Reference>> {
        let v = self.members(selection?)?;
        (!v.is_empty() && v.iter().all(|r| matches!(r, Reference::Body(_)))).then_some(v)
    }

    /// A combine's operation, tools kept, target and tools.
    pub(super) fn combine(&self, it: &TimelineEntry) -> Detail {
        let seg = self.seg;
        let d = seg.data_of(it.id);
        let mut map = Map::new();
        let Some(p) = seg.root_part(d).map(|r| r.end) else {
            return Detail::Other(map);
        };
        let operation = match u32_at(d, p) {
            Some(0) => Some("JoinFeatureOperation"),
            Some(1) => Some("CutFeatureOperation"),
            Some(2) => Some("IntersectFeatureOperation"),
            _ => None,
        };
        if let Some(o) = operation {
            map.insert("operation".into(), json!(o));
        }
        // The tools' removals from other components (mitcad#104): `u32 n |
        // n refs` to body removals (`RemoveBodyFeature`), which consume
        // tools there instead of the body records below.
        let removals = u32_at(d, p + 4).filter(|&n| n <= 100);
        let mut k = Some(p + 8);
        for _ in 0..removals.unwrap_or(0) {
            k = k.and_then(|q| ref_end(seg, d, q));
        }
        let Some(k) = k else {
            return Detail::Other(map);
        };
        let removed = removals.is_some_and(|n| n > 0);
        let keep = d.get(k).copied().filter(|&k| k <= 1);
        if let Some(k) = keep {
            map.insert("isKeepToolBodies".into(), json!(k == 1));
        }
        // `u32 1 | ref | u32 | u32 0`, then the lists.
        let lists = (u32_at(d, k + 2) == Some(1))
            .then(|| ref_end(seg, d, k + 6))
            .flatten()
            .and_then(|q| lists_at(seg, d, q + 8, 8, 0));
        if let Some(l) = lists
            && let [Some(target)] = l.last[..]
            && (l.records.is_empty() == (keep == Some(1))
                || (removed && keep == Some(0) && l.records.is_empty()))
        {
            let tools: Option<Vec<Reference>> = l
                .first
                .iter()
                .map(|s| self.bodies_of(*s))
                .collect::<Option<Vec<_>>>()
                .map(|v| v.into_iter().flatten().collect());
            if let (Some(mut target), Some(tools)) = (self.bodies_of(Some(target)), tools)
                && target.len() == 1
                && !tools.is_empty()
            {
                map.insert("targetBody".into(), json_value(&target.remove(0)));
                map.insert("toolBodies".into(), json_value(&tools));
            }
        }
        // A combine whose tools are bodies of other documents lists the
        // body record it made where the target is (mitcad#196): the tools
        // are the selections of the first list, the target the only other
        // selection among the item's inputs.
        if !map.contains_key("targetBody")
            && let Some((first, _)) = ref_end(seg, d, k + 6).and_then(|q| ref_list(seg, d, q + 8))
        {
            let tool_selections: Vec<u64> = first.iter().flatten().copied().collect();
            let others: Vec<u64> = self
                .selections(it)
                .into_iter()
                .filter(|s| !tool_selections.contains(s))
                .collect();
            let tools: Option<Vec<Reference>> = tool_selections
                .iter()
                .map(|s| self.bodies_of(Some(*s)))
                .collect::<Option<Vec<_>>>()
                .map(|v| v.into_iter().flatten().collect());
            if let ([target], Some(tools)) = (&others[..], tools)
                && !tools.is_empty()
                && let Some(mut target) = self.bodies_of(Some(*target))
                && target.len() == 1
            {
                map.insert("targetBody".into(), json_value(&target.remove(0)));
                map.insert("toolBodies".into(), json_value(&tools));
            }
        }
        Detail::Other(map)
    }

    /// A split's tool, split bodies and whether the tool is extended.
    pub(super) fn split(&self, it: &TimelineEntry) -> Detail {
        let seg = self.seg;
        let d = seg.data_of(it.id);
        let mut map = Map::new();
        let Some(p) = seg.root_part(d).map(|r| r.end) else {
            return Detail::Other(map);
        };
        let extend = d.get(p).copied().filter(|&e| e <= 1);
        let lists = (u32_at(d, p + 1) == Some(1))
            .then(|| ref_end(seg, d, p + 5))
            .flatten()
            .and_then(|q| lists_at(seg, d, q + 8, 4, 4));
        if let Some(l) = lists
            && let ([Some(tool)], [Some(split)]) = (&l.first[..], &l.last[..])
        {
            if let Some(bodies) = self.bodies_of(Some(*split)) {
                map.insert("splitBodies".into(), json_value(&bodies));
            }
            // A plane, face or body; with several tools the first and all
            // of them (the pieces are cut by each in turn).
            if let Some(t) = self.members(*tool).filter(|t| !t.is_empty()) {
                map.insert("splittingTool".into(), json_value(&t[0]));
                if t.len() > 1 {
                    map.insert("splittingTools".into(), json_value(&t));
                }
            }
            if let Some(e) = extend {
                map.insert("isSplittingToolExtended".into(), json!(e == 1));
            }
        }
        Detail::Other(map)
    }

    /// A pattern's or mirror's objects (its first selection) and their
    /// kind.
    pub(super) fn pattern_objects(&self, it: &TimelineEntry) -> Option<(Vec<Reference>, String)> {
        let first = *self.selections(it).first()?;
        let objects = self.members(first)?;
        let kind = match objects.first()? {
            Reference::Feature(_) => "FeaturesPatternType",
            Reference::Body(_) => "BodiesPatternType",
            Reference::Face(_) => "FacesPatternType",
            _ => return None,
        };
        let same = objects
            .iter()
            .all(|r| std::mem::discriminant(r) == std::mem::discriminant(&objects[0]));
        same.then(|| (objects, kind.to_owned()))
    }

    /// A mirror's plane: the member of its second selection.
    pub(super) fn mirror_plane(&self, it: &TimelineEntry) -> Option<Reference> {
        let second = *self.selections(it).get(1)?;
        let mut v = self.members(second)?;
        (v.len() == 1 && matches!(v[0], Reference::ConstructionPlane(_) | Reference::Face(_)))
            .then(|| v.remove(0))
    }

    /// The direction inputs of an item: the axis, edge or face each names,
    /// and its stored direction (a unit vector) and point where it has
    /// them ([`direction_line`]).
    #[allow(clippy::type_complexity)]
    pub(super) fn directions(
        &self,
        it: &TimelineEntry,
    ) -> Vec<(Option<Reference>, Option<Vec3>, Option<Vec3>)> {
        self.item_inputs(it)
            .into_iter()
            .filter(|&i| self.seg.guid_of(i) == Some(DIRECTION_INPUT))
            .map(|i| {
                let entity = self
                    .seg
                    .ref_ids(self.seg.data_of(i))
                    .into_iter()
                    .find_map(|r| match self.seg.guid_of(r) {
                        // A sketch line has no target object: its tags name
                        // it (mitcad#186).
                        Some(ENTITY_REF) => self.member(r).or_else(|| self.entity_target(r)),
                        Some(FACE_REF) => self.member(r),
                        _ => None,
                    });
                let line = direction_line(self.seg, i);
                (entity, line.map(|(_, d)| d), line.map(|(p, _)| p))
            })
            .collect()
    }

    /// How many new bodies a pattern or mirror makes: after its root part
    /// two references (its data and the item's), then `u32 0 | u32 n | n`
    /// body records ([`BODY_RECORD`]). A mirror of bodies that makes none
    /// joins them with their images (mitcad#96: every mirror of the
    /// learning dump).
    pub(super) fn new_bodies(&self, it: &TimelineEntry) -> Option<usize> {
        let seg = self.seg;
        let d = seg.data_of(it.id);
        let first = seg.ref_at(d, seg.root_part(d)?.end)?;
        let second = seg.ref_at(d, first.end)?;
        let p = second.end;
        let n = u32_at(d, p + 4).filter(|&n| u32_at(d, p) == Some(0) && n <= 10_000)?;
        let mut q = p + 8;
        for _ in 0..n {
            let r = seg.ref_at(d, q)?;
            if seg.guid_of(r.id) != Some(BODY_RECORD) {
                return None;
            }
            q = r.end;
        }
        Some(n as usize)
    }

    /// A hole's points (its key point inputs, component space, cm). A
    /// board's hole (mitcad#2493) leaves out the key point of its own part
    /// ([`board_hole_far_point`]). A point the inputs give twice is one
    /// hole (mitcad#4300: a hole on another component's face, whose input
    /// list names its point twice; two holes at one place made two
    /// coincident tools, and the cut of both gave a face whose outlines
    /// cross).
    pub(super) fn hole_points(&self, it: &TimelineEntry) -> Vec<Vec3> {
        let far = board_hole_far_point(self.seg, it);
        distinct_points(
            self.item_inputs(it)
                .into_iter()
                .filter(|&i| Some(i) != far)
                .filter_map(|i| key_point(self.seg, i).map(|(p, _)| p)),
        )
    }
}

/// How close two of a hole's points (cm) are to be the same point: well
/// below the import's geometric tolerance (0.01 mm), above the rounding of
/// the stored coordinates.
const SAME_POINT: f64 = 1e-7;

/// `points` in their order, each once: a point within [`SAME_POINT`] of an
/// earlier one is left out (mitcad#4300).
pub(super) fn distinct_points(points: impl IntoIterator<Item = Vec3>) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = Vec::new();
    for p in points {
        let same = |q: &Vec3| (0..3).all(|k| (p[k] - q[k]).abs() <= SAME_POINT);
        if !out.iter().any(same) {
            out.push(p);
        }
    }
    out
}

/// The key point of a board hole's own part (mitcad#2493,
/// [`PCB_HOLE`]): the first reference after its object header, a key point
/// on the board's other face (the far end of the hole, the hole's own
/// point on the face it starts from being among the hole record's inputs),
/// which the item's input list repeats at its end. `None` for other items.
pub(super) fn board_hole_far_point(seg: &Segment, it: &TimelineEntry) -> Option<u64> {
    if it.class != PCB_HOLE {
        return None;
    }
    let d = seg.data_of(it.id);
    let (_, first) = seg
        .refs_in(d, super::super::stream::header_end(d)?, d.len())
        .into_iter()
        .next()?;
    (seg.guid_of(first.id) == Some(KEY_POINT)).then_some(first.id)
}

/// Fills a mirror's detail map with its objects and plane.
pub(super) fn mirror_map(b: &Builder, it: &TimelineEntry) -> Map<String, Value> {
    let mut map = Map::new();
    if let Some(p) = b.mirror_plane(it) {
        map.insert("mirrorPlane".into(), json_value(&p));
    }
    if let Some((objects, kind)) = b.pattern_objects(it) {
        map.insert("inputEntities".into(), json_value(&objects));
        map.insert("patternEntityType".into(), json!(kind));
    }
    map
}

#[cfg(test)]
mod tests {
    use super::distinct_points;

    #[test]
    fn a_hole_point_given_twice_is_one_hole() {
        // A hole on another component's face names its point twice
        // (mitcad#4300): one hole there; points apart stay, in their order.
        let a = [0.4, 0.4, -1.0];
        let b = [0.4 + 4e-8, 0.4, -1.0];
        let c = [1.5, 0.4, -1.0];
        assert_eq!(distinct_points([a, b, c, a]), vec![a, c]);
        let d = [0.4 + 1e-5, 0.4, -1.0];
        assert_eq!(distinct_points([a, d]), vec![a, d]);
    }
}
