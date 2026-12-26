// SPDX-License-Identifier: MIT
//! The file's captured positions (`Snapshot` items, mitcad#75; what the
//! decoder gives: SCHEMA.md §5.3 `Snapshot`) as Mitcad's
//! `capture_position` features, and where they leave the occurrences.
//!
//! A captured position lists occurrence paths from its component with
//! their placements in that component. The transforms the file stores for
//! the occurrences are older than the captured positions: the joints and
//! as-built joints of the file hold at the captured placements, not at the
//! stored transforms, also those before the captured position *(the
//! designs read)*. So the file places an occurrence at the end of its
//! timeline at its last captured placement, else at its stored transform
//! ([`Captures::final_placement`]); the occurrences take those as their
//! own placements ([`Captures::last`]), and each captured position comes
//! in at its point of the timeline.
//!
//! The items before an occurrence's first captured position were made
//! with it at its stored transform, and those between two captured
//! positions with it at the earlier one: where the import moves geometry
//! from one component's coordinates into another's (a sketch of one
//! component used by an item of another, faces of other components as
//! planes), it takes the placements at the item's point of the timeline
//! ([`Captures::placement_at`], mitcad#86), not the ones the occurrences
//! start at. Before a relationship item, an occurrence of its rows that the
//! file did not move before the item and that a later captured position
//! places starts where the file has it right after the item
//! ([`Captures::start_at`], mitcad#4040).
//!
//! A path level whose occurrence the decoder does not find (the file names
//! some top-level occurrences in captured positions by other ids than
//! their own) is the occurrence that places the component the next level
//! sits in, where one occurrence does; the same id elsewhere is then that
//! occurrence too. Levels inside components of other documents are left
//! out, and so are grounded occurrences (Mitcad does not move them),
//! except one of a component of another document that the file places
//! only along the paths inside it (mitcad#1892, mitcad#2449).
//!
//! A path level of this design that no occurrence object of the file
//! holds (the decoder's `unknown_levels`) and that the ids learnt above
//! do not name is an occurrence the design no longer has: the file's
//! captured position still lists it, but it places nothing there either,
//! so it is counted apart ([`Captured::gone`]), not left out (mitcad#3003).

use std::collections::{BTreeMap, HashMap};

use mitcad_dump::{Dump, Mat4, OccurrenceNode};
use mitcad_model::assembly::{Assembly, inverse};
use mitcad_model::{ComponentUid, OccurrenceUid, Transform};
use serde_json::Value;

use crate::components::{self, Components};
use crate::references::Steps;

/// The occurrences one captured position places: in their parents'
/// coordinates, and why others it lists are left out.
#[derive(Debug, Clone, Default)]
pub struct Captured {
    pub positions: Vec<(OccurrenceUid, Transform)>,
    pub left_out: Vec<String>,
    /// The positions of occurrences the design no longer has (see the
    /// module documentation).
    pub gone: usize,
}

/// A captured position of an occurrence inside a component of another
/// document ([`Captures::inside`]).
#[derive(Debug, Clone, PartialEq)]
pub struct InsidePosition {
    /// The captured position's timeline index.
    pub index: i64,
    /// The path's occurrences in this design, from the captured position's
    /// component down to the occurrence of the other document's component.
    pub outer: Vec<OccurrenceUid>,
    /// The GUIDs of the levels inside that component, from the outermost
    /// down (the other document's occurrences carry them).
    pub inner: Vec<String>,
    /// The last level's placement in the captured position's component
    /// (mm).
    pub placement: Transform,
    /// The placement in the same component of the last of `outer`, where
    /// the same captured position lists that occurrence too: the levels
    /// inside are placed relative to it, as the captured position has
    /// them, not relative to where the timeline has the occurrence at its
    /// end (mitcad#3057: a captured position of the reported assembly
    /// package's top design lists a wheel assembly 90 mm from where it
    /// ends, and the side parts inside it, where their side assembly has
    /// them, read as 94 to 109 mm off).
    pub above: Option<Transform>,
}

/// The file's captured positions in Mitcad's terms.
#[derive(Debug, Default, Clone)]
pub struct Captures {
    /// Each occurrence's last placement in its parent: where its
    /// placements put it last, else its last captured placement.
    last: HashMap<OccurrenceUid, Transform>,
    /// Each captured occurrence's stored transform and its captured
    /// placements by timeline index, in timeline order.
    placements: HashMap<OccurrenceUid, (Transform, Vec<(i64, Transform)>)>,
    /// Each captured position by its timeline index.
    pub items: HashMap<i64, Captured>,
    /// Where the timeline's items put each occurrence (mitcad#81): its
    /// path's placement in the root component after each item (by its
    /// timeline index), in timeline order.
    steps: HashMap<OccurrenceUid, Vec<(Option<i64>, Transform)>>,
    /// The same in the occurrence's parent, for the items with an index.
    local_steps: HashMap<OccurrenceUid, Vec<(i64, Transform)>>,
    /// Each step in the occurrence's parent, made relative to the parent
    /// along the path the step is of, in timeline order: an occurrence
    /// inside a component placed several times has one placement in its
    /// parent but a placement in the root per path, which tells no parent
    /// placement apart ([`Captures::steps`] keeps the first path's).
    path_steps: HashMap<OccurrenceUid, Vec<(Option<i64>, Transform)>>,
    /// The positions of occurrences inside components of other documents
    /// (left out of the replay: those components are empty until the
    /// import fills them from the documents' files, mitcad#196).
    pub(crate) inside: Vec<InsidePosition>,
    /// The parts of items in other components (mitcad#169), by index:
    /// the index of their item, whose point of the timeline they are at
    /// (their own indices come after the timeline's items).
    parts: HashMap<i64, i64>,
    /// Loose sketches (sketches no sketch item holds, mitcad#2493), by
    /// index: the index of the item that names them, whose point of the
    /// timeline they are at.
    loose_sketches: HashMap<i64, i64>,
    /// The occurrences of components of other documents whose placements
    /// were worked out from the paths inside them (mitcad#1892): the file
    /// keeps no placement of their own, so they are placed there even
    /// where they are grounded (mitcad#2449).
    worked_out: std::collections::BTreeSet<OccurrenceUid>,
    /// Each occurrence inside a copied component of another document that
    /// the design's captured positions place ([`Captures::add_inside`]):
    /// its placements in its parent by timeline index, in timeline order
    /// ([`Captures::next_in_copy`], mitcad#4041).
    inside_trail: HashMap<OccurrenceUid, Vec<(i64, Transform)>>,
}

impl Captures {
    /// Whether the occurrence's placement was worked out from the paths
    /// inside it ([`Captures::last`] places it even where it is grounded,
    /// mitcad#2449).
    pub(crate) fn worked_out(&self, occurrence: OccurrenceUid) -> bool {
        self.worked_out.contains(&occurrence)
    }

    /// The point of the timeline of the item at `index`: its own index,
    /// or for a part of an item in another component that item's, and for
    /// a loose sketch (mitcad#2493) the item's that names it.
    pub(crate) fn timeline_at(&self, index: i64) -> i64 {
        self.parts
            .get(&index)
            .or_else(|| self.loose_sketches.get(&index))
            .copied()
            .unwrap_or(index)
    }

    /// Whether the item at `index` is a loose sketch (mitcad#2493): given
    /// before the item that names it, with a larger index.
    pub(crate) fn is_loose_sketch(&self, index: i64) -> bool {
        self.loose_sketches.contains_key(&index)
    }

    /// The indices of the parts of the item at `index` in other
    /// components, in order.
    pub(crate) fn parts_of(&self, index: i64) -> Vec<i64> {
        let mut parts: Vec<i64> = self
            .parts
            .iter()
            .filter(|&(_, &of)| of == index)
            .map(|(&part, _)| part)
            .collect();
        parts.sort_unstable();
        parts
    }

    /// Where the file places an occurrence at the end of its timeline:
    /// its last captured placement, else its stored transform (`stored`).
    pub fn final_placement(&self, occurrence: OccurrenceUid, stored: Transform) -> Transform {
        self.last.get(&occurrence).copied().unwrap_or(stored)
    }

    /// Where the file places an occurrence in its parent right after the
    /// item at timeline index `index`, where its placements say (None
    /// before its first or when it has none).
    pub fn placement_after(
        &self,
        assembly: &Assembly,
        occurrence: OccurrenceUid,
        index: i64,
    ) -> Option<Transform> {
        let index = self.timeline_at(index);
        let world = self.world_after(occurrence, index)?;
        let parent_component = assembly.occurrence(occurrence).map(|o| o.parent);
        let parent = parent_component.and_then(|c| self.parent_world_after(assembly, c, index));
        Some(match parent {
            Some(p) => inverse(&p).after(&world),
            None if parent_component.is_none_or(|c| c.is_root()) => world,
            // A parent placed several times: along the steps' own paths.
            None => self.path_step_after(occurrence, index)?,
        })
    }

    /// Where the file next records the occurrence after the item at
    /// `index`, when it records none at the item itself: the timeline index
    /// of its first placement step after the item (mitcad#4025: a
    /// relationship moved a magazine back 231 mm along a profile, the file
    /// keeps no placement of that move, and its next one, a captured
    /// position's, has the magazine where the relationship's row holds).
    pub fn next_step(&self, occurrence: OccurrenceUid, index: i64) -> Option<i64> {
        let index = self.timeline_at(index);
        let steps = self.steps.get(&occurrence)?;
        if steps.iter().any(|(i, _)| *i == Some(index)) {
            return None;
        }
        steps
            .iter()
            .filter_map(|(i, _)| *i)
            .filter(|i| *i > index)
            .min()
    }

    /// Where the file next records an occurrence inside a component of
    /// another document after the item at `index` (mitcad#4159): the first
    /// later captured position that lists the path through this design's
    /// occurrences `outer` and the levels `inner` inside that component
    /// (their GUIDs), with the placement of `outer`'s last occurrence
    /// there in the same component (the captured position's own where it
    /// lists it, else where the file places it then). Placement and
    /// occurrence are in the captured position's component (mm).
    ///
    /// The reported frame assembly's relationship slides a T-nut inside a
    /// belt idler sub-assembly 76.15 mm and leaves the sub-assembly where
    /// it is: the placement the file keeps with the T-nut's face is where
    /// it was picked, before that move; the next captured position that
    /// lists it has it where the relationship's offset holds.
    pub fn next_inside(
        &self,
        assembly: &Assembly,
        outer: &[OccurrenceUid],
        inner: &[String],
        index: i64,
    ) -> Option<(Transform, Transform)> {
        let index = self.timeline_at(index);
        let next = self
            .inside
            .iter()
            .filter(|p| p.index > index && p.outer == outer && p.inner == inner)
            .min_by_key(|p| p.index)?;
        let above = next.above.unwrap_or_else(|| {
            outer.iter().fold(Transform::IDENTITY, |t, o| {
                let stored = assembly
                    .occurrence(*o)
                    .map_or(Transform::IDENTITY, |x| x.transform);
                t.after(
                    &self
                        .placement_after(assembly, *o, next.index)
                        .unwrap_or(stored),
                )
            })
        });
        Some((above, next.placement))
    }

    /// Where the replay may start an occurrence for the item at `index`
    /// (mitcad#4040), in its parent: where the file places it right after
    /// the item (its last placement step up to the item; where the item
    /// records none, where the file has it before the item), when every
    /// placement the file records for it before the item is one and the
    /// same (the file did not move it before the item) and a later captured
    /// position places it, so that its end placement comes from there and
    /// not from where it starts. None otherwise: the occurrence starts
    /// where the file places it at its end ([`Captures::last`]).
    ///
    /// The occurrences start at their end placements, which is the file's
    /// state at an item only where nothing moves them after it. In the
    /// reported frame assembly a nut housing sat there, 7.64 mm along a
    /// profile and 25 mm higher than the file has it at the relationship
    /// that places it, and a belt idler sub-assembly turned over and 220 mm
    /// away: the relationships' solves moved them from there to where their
    /// rows hold, which is not where the file has them, and the sets were
    /// left out. Where the item itself moves the occurrence (a part
    /// inserted away from the assembly and put in place by its
    /// relationship), the replay's solve from where the file has it before
    /// the item ends elsewhere along the directions the rows leave free (12
    /// to 600 mm in that assembly), so it starts where the item leaves it.
    pub fn start_at(&self, occurrence: OccurrenceUid, index: i64) -> Option<Transform> {
        let index = self.timeline_at(index);
        let steps = self.local_steps.get(&occurrence)?;
        let mut before = steps.iter().filter(|(at, _)| *at < index).map(|(_, t)| t);
        let first = *before.next()?;
        if !before.all(|t| agrees(t, &first)) {
            return None;
        }
        let at_item = steps
            .iter()
            .find(|(at, _)| *at == index)
            .map_or(first, |(_, t)| *t);
        let placed_later = self
            .items
            .iter()
            .any(|(at, c)| *at > index && c.positions.iter().any(|(o, _)| *o == occurrence));
        placed_later.then_some(at_item)
    }

    /// Why [`Captures::start_at`] gives no start for the occurrence at the
    /// item at `index`, with the placements the file records for it (for
    /// the trace).
    pub fn why_not_start_at(&self, occurrence: OccurrenceUid, index: i64) -> String {
        let at = self.timeline_at(index);
        let Some(steps) = self.local_steps.get(&occurrence) else {
            return "the file records no placement of it".to_owned();
        };
        let listed: Vec<String> = steps
            .iter()
            .map(|(i, t)| format!("{i}: {:?}", t.translation))
            .collect();
        let placed_later = self
            .items
            .iter()
            .any(|(i, c)| *i > at && c.positions.iter().any(|(o, _)| *o == occurrence));
        format!(
            "timeline index {at}, placements {}, a later captured position places it: \
             {placed_later}",
            listed.join("; ")
        )
    }

    /// Whether the captured position at timeline index `index` places the
    /// occurrence (mitcad#4040).
    pub fn captured_at(&self, occurrence: OccurrenceUid, index: i64) -> bool {
        self.items
            .get(&index)
            .is_some_and(|c| c.positions.iter().any(|(o, _)| *o == occurrence))
    }

    /// Whether the next item after the one at `index` that places the
    /// occurrence (a placement step the file records for it, or a captured
    /// position that lists it) is a captured position (mitcad#4233): the
    /// replay puts the occurrence where the file has it there, whatever
    /// the items between leave it at; also where the file records a
    /// placement at the item itself. Also where that next item is a
    /// relationship at which the file puts the occurrence back where it was
    /// before a captured position ([`Captures::put_back`], mitcad#4303):
    /// the replay records that placement as a captured position there.
    pub fn next_placed_by_capture(&self, occurrence: OccurrenceUid, index: i64) -> bool {
        let index = self.timeline_at(index);
        let step = self
            .steps
            .get(&occurrence)
            .into_iter()
            .flatten()
            .filter_map(|(i, _)| *i)
            .filter(|i| *i > index)
            .min();
        // A relationship item at which the file puts the occurrence back
        // where it had it before a captured position: the replay records
        // that placement as a captured position of the item (mitcad#4303).
        if step.is_some_and(|s| self.put_back(occurrence, s).is_some()) {
            return true;
        }
        let captured = self
            .items
            .iter()
            .filter(|(at, c)| **at > index && c.positions.iter().any(|(o, _)| *o == occurrence))
            .map(|(at, _)| *at)
            .min();
        match (step, captured) {
            (_, None) => false,
            (None, Some(_)) => true,
            (Some(s), Some(c)) => c <= s || self.captured_at(occurrence, s),
        }
    }

    /// Where the file puts the occurrence back at the item at `index`, in
    /// its parent (mitcad#4303): the file records a placement of it at the
    /// item, elsewhere than its placement before the item, whose origin is
    /// where the file had it before the last captured position before the
    /// item (the occurrence moved by that captured position, or by an item
    /// after it), turned as it was then or as it was right before the item.
    /// None otherwise.
    ///
    /// The file's solve at a relationship item may drop what a captured
    /// position before it moved: in a frame assembly of the backup corpus
    /// a captured position slides two bearing housings and the threaded
    /// rods in them 20.13 mm along their profiles, a direction every row
    /// on them leaves free (and turns the rods about their own axes, which
    /// the rows leave free too); the next relationship puts a mirrored
    /// bearing on a moved rod, and the one after it, which names none of
    /// them, has the housings, the rods and the mirrored bearing back where
    /// they were before the captured position, the rods still turned as it
    /// turned them. MitCad's solves keep a captured position's moves, and no
    /// row tells the two places apart.
    pub fn put_back(&self, occurrence: OccurrenceUid, index: i64) -> Option<Transform> {
        let index = self.timeline_at(index);
        let steps = self.local_steps.get(&occurrence)?;
        let last_before = |at: i64| {
            steps
                .iter()
                .filter(|(i, _)| *i < at)
                .max_by_key(|(i, _)| *i)
                .map(|(_, t)| *t)
        };
        let at_item = steps.iter().find(|(i, _)| *i == index).map(|(_, t)| *t)?;
        let before = last_before(index)?;
        if agrees(&before, &at_item) {
            return None;
        }
        let captured = self.items.keys().copied().filter(|c| *c < index).max()?;
        let earlier = last_before(captured)?;
        // The origin back, the turn back or kept.
        let at_origin = Transform {
            linear: at_item.linear,
            translation: earlier.translation,
        };
        let kept_turn = Transform {
            linear: before.linear,
            translation: at_item.translation,
        };
        (agrees(&at_origin, &at_item)
            && (agrees(&earlier, &at_item) || agrees(&kept_turn, &at_item)))
        .then_some(at_item)
    }

    /// The occurrence's placement in its parent after the item at `index`
    /// along the paths its steps are of ([`Captures::path_steps`]).
    fn path_step_after(&self, occurrence: OccurrenceUid, index: i64) -> Option<Transform> {
        self.path_steps
            .get(&occurrence)?
            .iter()
            .filter(|(i, _)| i.is_some_and(|i| i <= index))
            .max_by_key(|(i, _)| *i)
            .map(|(_, t)| *t)
    }

    /// The path's placement in the root component after the item at
    /// `index`, by the occurrence's own placements.
    fn world_after(&self, occurrence: OccurrenceUid, index: i64) -> Option<Transform> {
        self.steps
            .get(&occurrence)?
            .iter()
            .filter(|(i, _)| i.is_some_and(|i| i <= index))
            .max_by_key(|(i, _)| *i)
            .map(|(_, t)| *t)
    }

    /// The placement in the root component of the (one) occurrence
    /// placing `component` after the item at `index`; None for the root.
    fn parent_world_after(
        &self,
        assembly: &Assembly,
        component: ComponentUid,
        index: i64,
    ) -> Option<Transform> {
        if component.is_root() {
            return None;
        }
        let o = only_placement_anywhere(assembly, component)?;
        let x = assembly.occurrence(o)?;
        self.world_after(o, index).or_else(|| {
            let local = self.final_placement(o, x.transform);
            if x.parent.is_root() {
                return Some(local);
            }
            // A level above placed several times has no one placement
            // in the root (as `parent_world`, mitcad#2492).
            self.parent_world_after(assembly, x.parent, index)
                .map(|u| u.after(&local))
        })
    }

    /// An occurrence inside a copied component of another document that
    /// the design's captured position at `index` placed (`references.rs`):
    /// its placement in its parent from then on, `stored` before.
    pub(crate) fn add_inside(
        &mut self,
        occurrence: OccurrenceUid,
        stored: Transform,
        index: i64,
        local: Transform,
    ) {
        self.last.insert(occurrence, local);
        let (_, by_index) = self
            .placements
            .entry(occurrence)
            .or_insert_with(|| (stored, Vec::new()));
        by_index.retain(|(at, _)| *at != index);
        by_index.push((index, local));
        by_index.sort_by_key(|(at, _)| *at);
        let trail = self.inside_trail.entry(occurrence).or_default();
        trail.retain(|(at, _)| *at != index);
        trail.push((index, local));
        trail.sort_by_key(|(at, _)| *at);
    }

    /// Where the design's captured positions next place an occurrence
    /// inside a copied component of another document after the item at
    /// `index` (its placement in its parent), when none places it at the
    /// item itself (mitcad#4041: a relationship moved a T-nut inside an
    /// inserted belt idler 32.24 mm along a profile, the file keeps that
    /// move only on the path to the T-nut, and the design's next captured
    /// position has the T-nut where the relationship's row holds). None
    /// for an occurrence no captured position places inside a copy.
    pub fn next_in_copy(&self, occurrence: OccurrenceUid, index: i64) -> Option<Transform> {
        let index = self.timeline_at(index);
        let trail = self.inside_trail.get(&occurrence)?;
        if trail.iter().any(|(at, _)| *at == index) {
            return None;
        }
        trail.iter().find(|(at, _)| *at > index).map(|(_, t)| *t)
    }

    /// Where the file has an occurrence inside a copied component of
    /// another document right after the item at `index` (its placement in
    /// its parent): where the last of the design's captured positions up
    /// to the item placed it inside, else its stored placement in that
    /// document. None for an occurrence no captured position places inside
    /// a copy. The copy's occurrences start where the captured positions
    /// leave them at the end (`prefill.rs`), so before the first of those
    /// the replay has such a part elsewhere than the file *(mitcad#4305:
    /// the frame assembly's relationship between a profile and a T-nut
    /// inside an inserted belt idler, which holds where the file places the
    /// idler after it with the T-nut where the idler's document stores it,
    /// was measured with the T-nut where the design's last captured
    /// position has it, 43.08 mm off and turned over)*.
    pub fn inside_after(&self, occurrence: OccurrenceUid, index: i64) -> Option<Transform> {
        let index = self.timeline_at(index);
        let trail = self.inside_trail.get(&occurrence)?;
        let stored = self.placements.get(&occurrence).map(|(s, _)| *s)?;
        Some(
            trail
                .iter()
                .take_while(|(at, _)| *at <= index)
                .last()
                .map_or(stored, |(_, t)| *t),
        )
    }

    /// The occurrences a captured position places, each at its last
    /// captured placement in its parent.
    pub(crate) fn last(&self) -> BTreeMap<OccurrenceUid, Transform> {
        self.last.iter().map(|(o, t)| (*o, *t)).collect()
    }

    /// Where the file has a captured occurrence at the item `index` of
    /// its timeline: where its placements put it before the item
    /// (mitcad#81), else its last captured placement before the item, else
    /// its stored transform. None for an occurrence that neither places
    /// (it stays at its stored transform).
    pub(crate) fn placement_at(&self, occurrence: OccurrenceUid, index: i64) -> Option<Transform> {
        let index = self.timeline_at(index);
        if let Some(steps) = self.local_steps.get(&occurrence) {
            return steps
                .iter()
                .filter(|(at, _)| *at < index)
                .max_by_key(|(at, _)| *at)
                .or(steps.first())
                .map(|(_, t)| *t);
        }
        let (stored, captured) = self.placements.get(&occurrence)?;
        Some(
            captured
                .iter()
                .take_while(|(at, _)| *at < index)
                .last()
                .map_or(*stored, |(_, t)| *t),
        )
    }
}

/// One position of a captured position as the decoder gives it.
struct Entry {
    index: i64,
    /// The component its path starts in.
    context: ComponentUid,
    path: Vec<Option<u64>>,
    guids: Vec<String>,
    /// The levels whose GUID no occurrence object of the file holds.
    unknown: Vec<usize>,
    matrix: Option<Mat4>,
}

/// The file's captured positions (see the module documentation).
pub(crate) fn read(
    dump: &Dump,
    components: &Components,
    assembly: &Assembly,
    outer: &HashMap<u64, Steps>,
) -> Captures {
    let mut entries = Vec::new();
    let mut out = Captures::default();
    let mut snapshots = Vec::new();
    for (position, item) in dump.timeline_items().iter().enumerate() {
        if let (Some(index), Some(of)) = (item.index, item.f3d.as_ref().and_then(|f| f.part_of)) {
            out.parts.insert(index, of);
        }
        // A loose sketch (mitcad#2493) is at the point of the item that
        // names it.
        if let (Some(index), Some(of)) = (item.index, item.f3d.as_ref().and_then(|f| f.sketch_for))
        {
            out.loose_sketches.insert(index, of);
        }
        if item.object_type() != Some("Snapshot") {
            continue;
        }
        let index = item.index.unwrap_or(position as i64);
        snapshots.push(index);
        let owner = item
            .f3d
            .as_ref()
            .and_then(|f| f.component)
            .and_then(|c| components.of_object(c))
            .unwrap_or(ComponentUid::ROOT);
        let detail = item
            .detail
            .as_ref()
            .and_then(|d| serde_json::to_value(d).ok())
            .unwrap_or(Value::Null);
        let Some(positions) = detail["positions"].as_array() else {
            continue;
        };
        if crate::tracing() && !detail["_f3d"]["joint_values"].is_null() {
            eprintln!(
                "import: captured position at {index}: joint values {}",
                detail["_f3d"]["joint_values"]
            );
        }
        out.items.insert(index, Captured::default());
        for p in positions {
            let f3d = &p["occurrence"]["_f3d"];
            let ids = |key: &str| f3d[key].as_array().cloned().unwrap_or_default();
            entries.push(Entry {
                index,
                context: f3d["context_component"]
                    .as_u64()
                    .and_then(|c| components.of_object(c))
                    .unwrap_or(owner),
                path: ids("path").iter().map(Value::as_u64).collect(),
                guids: ids("path_guids")
                    .iter()
                    .map(|g| g.as_str().unwrap_or_default().to_owned())
                    .collect(),
                unknown: ids("unknown_levels")
                    .iter()
                    .filter_map(|k| usize::try_from(k.as_u64()?).ok())
                    .collect(),
                matrix: serde_json::from_value(p["transform"].clone()).ok(),
            });
        }
    }
    // Levels not found: the occurrence placing the next level's parent,
    // learnt by their ids for the other paths.
    let mut learnt: HashMap<String, OccurrenceUid> = HashMap::new();
    for e in &entries {
        let mut component = e.context;
        for (k, id) in e.path.iter().enumerate() {
            let here = match id.and_then(|o| components.occurrence(o)) {
                Some(o) => Some(o),
                None => e
                    .path
                    .get(k + 1)
                    .copied()
                    .flatten()
                    .and_then(|next| components.occurrence(next))
                    .and_then(|next| assembly.occurrence(next))
                    .and_then(|next| only_placement(assembly, next.parent, component))
                    .inspect(|o| {
                        if let Some(g) = e.guids.get(k).filter(|g| !g.is_empty()) {
                            learnt.insert(g.clone(), *o);
                        }
                    }),
            };
            let Some(o) = here.and_then(|o| assembly.occurrence(o)) else {
                break;
            };
            component = o.component;
        }
    }
    // Each position in its parent's coordinates, parents first; where a
    // path's parents are not captured, their placements so far.
    let mut by_index: BTreeMap<i64, Vec<&Entry>> = BTreeMap::new();
    for e in &entries {
        by_index.entry(e.index).or_default().push(e);
    }
    for (index, mut list) in by_index {
        list.sort_by_key(|e| e.path.len());
        let captured = out.items.entry(index).or_default();
        // The occurrences of this design it lists, by their paths, at
        // their placements in the item's component.
        let mut listed: HashMap<Vec<OccurrenceUid>, Transform> = HashMap::new();
        for e in list {
            let path = match resolve(e, components, assembly, &learnt) {
                Ok(path) => path,
                Err(Unresolved::Inside(outer, inner)) => {
                    if let Some(placement) = e.matrix.as_ref().and_then(components::transform) {
                        if crate::tracing() {
                            eprintln!(
                                "import: captured position at {index} in {}: inside {} {inner:?} at {:?} (rows {:?})",
                                assembly.name(e.context),
                                outer
                                    .iter()
                                    .map(|o| assembly.occurrence_name(*o))
                                    .collect::<Vec<_>>()
                                    .join("/"),
                                placement.translation,
                                placement.linear,
                            );
                        }
                        let above = listed.get(&outer).copied();
                        out.inside.push(InsidePosition {
                            index,
                            outer,
                            inner,
                            placement,
                            above,
                        });
                    }
                    captured.left_out.push(INSIDE.to_owned());
                    continue;
                }
                Err(Unresolved::Why(why)) => {
                    if crate::tracing() {
                        eprintln!(
                            "import: captured position at {index}: {why}: path {:?}, GUIDs {:?}, \
                             in {}",
                            e.path,
                            e.guids,
                            assembly.name(e.context)
                        );
                    }
                    captured.left_out.push(why);
                    continue;
                }
                Err(Unresolved::Gone) => {
                    if crate::tracing() {
                        eprintln!(
                            "import: captured position at {index}: an occurrence no longer in \
                             the design: path {:?}, GUIDs {:?}, unknown levels {:?}, in {}",
                            e.path,
                            e.guids,
                            e.unknown,
                            assembly.name(e.context)
                        );
                    }
                    captured.gone += 1;
                    continue;
                }
            };
            let Some(world) = e.matrix.as_ref().and_then(components::transform) else {
                captured
                    .left_out
                    .push("its placement is not rigid".to_owned());
                continue;
            };
            listed.insert(path.clone(), world);
            let (&last, parents) = path.split_last().expect("a path");
            let Some(occurrence) = assembly.occurrence(last) else {
                continue;
            };
            if crate::tracing() {
                eprintln!(
                    "import: captured position at {index} in {}: {}{} at {:?} (rows {:?}), stored {:?} (rows {:?})",
                    assembly.name(e.context),
                    path.iter()
                        .map(|o| assembly.occurrence_name(*o))
                        .collect::<Vec<_>>()
                        .join("/"),
                    if occurrence.grounded {
                        " (grounded)"
                    } else {
                        ""
                    },
                    world.translation,
                    world.linear,
                    occurrence.transform.translation,
                    occurrence.transform.linear,
                );
            }
            if occurrence.grounded {
                captured
                    .left_out
                    .push(format!("{} is grounded", assembly.occurrence_name(last)));
                continue;
            }
            let parent = parents.iter().fold(Transform::IDENTITY, |t, o| {
                let stored = assembly
                    .occurrence(*o)
                    .map_or(Transform::IDENTITY, |x| x.transform);
                t.after(&out.last.get(o).copied().unwrap_or(stored))
            });
            let local = inverse(&parent).after(&world);
            captured.positions.retain(|(o, _)| *o != last);
            captured.positions.push((last, local));
            out.last.insert(last, local);
            let (_, by_index) = out
                .placements
                .entry(last)
                .or_insert_with(|| (occurrence.transform, Vec::new()));
            by_index.retain(|(at, _)| *at != index);
            by_index.push((index, local));
        }
    }
    read_steps(dump, components, assembly, outer, &mut out);
    follow_own_steps(assembly, &mut out);
    // What the occurrences' placements say a captured position placed
    // beyond the positions decoded: all of them where none are (those of
    // joints' values), else those its paths do not name (an empty path).
    for index in snapshots {
        let mut placed: Vec<OccurrenceUid> = out
            .path_steps
            .iter()
            .filter(|(_, steps)| steps.iter().any(|(i, _)| *i == Some(index)))
            .map(|(o, _)| *o)
            .collect();
        placed.sort();
        let mut added = Vec::new();
        let mut grounded = Vec::new();
        for o in placed {
            let Some(occurrence) = assembly.occurrence(o) else {
                continue;
            };
            let known = out
                .items
                .get(&index)
                .is_some_and(|c| c.positions.iter().any(|(p, _)| *p == o));
            if known {
                continue;
            }
            if occurrence.grounded {
                grounded.push(format!("{} is grounded", assembly.occurrence_name(o)));
                continue;
            }
            if let Some(local) = out.placement_after(assembly, o, index) {
                added.push((o, local));
            }
        }
        if added.is_empty() && grounded.is_empty() {
            continue;
        }
        let captured = out.items.entry(index).or_default();
        for _ in &added {
            // An empty path the placements made up for.
            if let Some(k) = captured
                .left_out
                .iter()
                .position(|w| w == "a position names no occurrence")
            {
                captured.left_out.remove(k);
            }
        }
        captured.positions.extend(added);
        captured.left_out.extend(grounded);
    }
    out
}

/// A captured position's decoded placement of an occurrence and where the
/// occurrence's own placements put it after that item agree within the
/// import's geometric tolerance (0.01 mm, mitcad#224).
pub(crate) fn agrees(a: &Transform, b: &Transform) -> bool {
    (0..3).all(|r| {
        (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= 1e-5)
            && (a.translation[r] - b.translation[r]).abs() <= 0.01
    })
}

/// Each captured position's occurrences where the occurrences' own
/// placements put them after its item, where those say otherwise than the
/// position decoded (mitcad#3057). The positions are what the captured
/// position recorded; the occurrences' placements are where the file left
/// them once its item was recomputed, and they win, as at the end of the
/// timeline ([`Captures::last`]). In the reported assembly package a geared
/// motor's captured position of joints' values records its motor group
/// 58.52 mm along the motor's axis and turned 22.1° about it, with the
/// motor's stator, which its own document grounds: the file keeps the
/// stator, and the group joined to it, where they are (the occurrences'
/// placements after the item: the bearing and gear where they were, no
/// step at all for the gearbox's shell and lid). The decoded placements
/// left the gearbox's lid, shell and bearing 58.52 mm off at the end, and
/// the top design's two joints on the lids no longer held.
fn follow_own_steps(assembly: &Assembly, out: &mut Captures) {
    let mut indices: Vec<i64> = out.items.keys().copied().collect();
    indices.sort_unstable();
    for index in indices {
        let positions = out.items[&index].positions.clone();
        let mut followed = Vec::with_capacity(positions.len());
        for (o, local) in positions {
            let Some(step) = out
                .placement_after(assembly, o, index)
                .filter(|step| !agrees(step, &local))
            else {
                followed.push((o, local));
                continue;
            };
            if crate::tracing() {
                eprintln!(
                    "import: captured position at {index} puts {} at {:?} (rows {:?}); its own placements have it at {:?} (rows {:?}) after the item: those taken",
                    assembly.occurrence_name(o),
                    local.translation,
                    local.linear,
                    step.translation,
                    step.linear,
                );
            }
            if let Some((_, by_index)) = out.placements.get_mut(&o) {
                for (at, t) in by_index.iter_mut() {
                    if *at == index {
                        *t = step;
                    }
                }
            }
            followed.push((o, step));
        }
        if let Some(captured) = out.items.get_mut(&index) {
            captured.positions = followed;
        }
    }
}

/// The occurrences' placements (mitcad#81): each step in the root
/// component, and the last one in the parent as the occurrence's last
/// placement (it wins over the captured positions, which it includes).
fn read_steps(
    dump: &Dump,
    components: &Components,
    assembly: &Assembly,
    outer: &HashMap<u64, Steps>,
    out: &mut Captures,
) {
    fn walk(
        nodes: &[OccurrenceNode],
        parent: Option<&PathPlacements>,
        components: &Components,
        outer: &HashMap<u64, Steps>,
        out: &mut Captures,
    ) {
        for n in nodes {
            let f3d = n.f3d.as_ref();
            let matrix = match parent {
                None => n.transform,
                Some(_) => f3d.and_then(|f| f.local_transform),
            };
            let stored_local = matrix
                .as_ref()
                .and_then(components::transform)
                .unwrap_or(Transform::IDENTITY);
            let stored = match n.transform2.as_ref().and_then(components::transform) {
                Some(world) => world,
                None => parent.map_or(stored_local, |p| p.stored.after(&stored_local)),
            };
            // An occurrence of a component of another document placed along
            // paths inside it: its own placements worked out from those
            // (`references::outer_placements`, mitcad#1892).
            let worked_out = f3d
                .and_then(|f| f.object_id)
                .and_then(|id| outer.get(&id))
                .cloned();
            let read: Option<Vec<(Option<i64>, Transform)>> = f3d
                .and_then(|f| f.placements.as_ref())
                .and_then(|steps| {
                    steps
                        .iter()
                        .map(|s| Some((s.index, components::transform(s.transform.as_ref()?)?)))
                        .collect()
                })
                .filter(|r: &Vec<_>| !r.is_empty());
            let from_inside = worked_out.is_some();
            let read = worked_out.or(read);
            let o = f3d
                .and_then(|f| f.object_id)
                .and_then(|id| components.occurrence(id));
            if let (Some(read), Some(o)) = (&read, o) {
                if from_inside {
                    out.worked_out.insert(o);
                }
                out.steps.entry(o).or_insert_with(|| read.clone());
                let local = out.path_steps.entry(o).or_default();
                for &(index, world) in read {
                    if local.iter().any(|(at, _)| *at == index) {
                        continue;
                    }
                    let placed = match parent {
                        Some(p) => inverse(&p.after(index)).after(&world),
                        None => world,
                    };
                    local.push((index, placed));
                }
                local.sort_by_key(|(at, _)| *at);
            }
            if n.is_referenced_component != Some(true) {
                // The children's parent path: this occurrence's steps, else
                // its parent's moved by its stored placement.
                let steps = match read {
                    Some(read) => read,
                    None => parent.map_or_else(Vec::new, |p| {
                        p.steps
                            .iter()
                            .map(|&(i, t)| (i, t.after(&stored_local)))
                            .collect()
                    }),
                };
                let path = PathPlacements { steps, stored };
                walk(
                    n.children.as_deref().unwrap_or_default(),
                    Some(&path),
                    components,
                    outer,
                    out,
                );
            }
        }
    }
    walk(
        dump.occurrences.as_deref().unwrap_or_default(),
        None,
        components,
        outer,
        out,
    );
    // Parents first, so that each local placement is made relative to the
    // parent's last one.
    let mut placed: Vec<(usize, OccurrenceUid)> = out
        .steps
        .keys()
        .map(|o| (depth(assembly, *o), *o))
        .collect();
    placed.sort();
    for (_, o) in placed {
        let Some(occurrence) = assembly.occurrence(o) else {
            continue;
        };
        // A grounded occurrence stays where the file stores it, unless the
        // file stores no placement of its own: an occurrence of a
        // component of another document placed along the paths inside it
        // (mitcad#2449: a grounded shell of an assembly stayed at the
        // identity its insert gives, all the parts in it 53 mm off).
        if occurrence.grounded && !out.worked_out.contains(&o) {
            continue;
        }
        let Some(world) = out.steps[&o].last().map(|(_, t)| *t) else {
            continue;
        };
        let parent = parent_world(assembly, out, occurrence.parent);
        let local = match parent {
            Some(p) => inverse(&p).after(&world),
            None if occurrence.parent.is_root() => world,
            // A parent placed several times: the last step along its path.
            None => match out.path_steps.get(&o).and_then(|s| s.last()) {
                Some(&(_, t)) => t,
                None => continue,
            },
        };
        out.last.insert(o, local);
    }
    let locals: HashMap<OccurrenceUid, Vec<(i64, Transform)>> = out
        .path_steps
        .iter()
        .map(|(o, steps)| {
            let list = steps
                .iter()
                .filter_map(|(i, _)| {
                    Some((
                        i.as_ref().copied()?,
                        out.placement_after(assembly, *o, (*i)?)?,
                    ))
                })
                .collect();
            (*o, list)
        })
        .collect();
    out.local_steps = locals;
    if crate::tracing() {
        // Every occurrence's placements in its parent after the items that
        // placed it (mitcad#4303).
        let mut listed: Vec<(&OccurrenceUid, &Vec<(i64, Transform)>)> =
            out.local_steps.iter().collect();
        listed.sort_by_key(|(o, _)| **o);
        for (o, steps) in listed {
            let text: Vec<String> = steps
                .iter()
                .map(|(i, t)| format!("{i}: {:?}", t.translation))
                .collect();
            eprintln!(
                "import: placements of {} in its parent: {}",
                assembly.occurrence_name(*o),
                text.join("; ")
            );
        }
    }
}

/// Where one occurrence path is in the root component: after each item
/// that placed it (in timeline order) and as stored.
struct PathPlacements {
    steps: Vec<(Option<i64>, Transform)>,
    stored: Transform,
}

impl PathPlacements {
    /// The path's placement after the item at `index` (its last step where
    /// the item has no index), else as stored.
    fn after(&self, index: Option<i64>) -> Transform {
        let step = match index {
            Some(index) => self
                .steps
                .iter()
                .filter(|(i, _)| i.is_some_and(|i| i <= index))
                .max_by_key(|(i, _)| *i),
            None => self.steps.last(),
        };
        step.map_or(self.stored, |(_, t)| *t)
    }
}

/// How deep an occurrence is placed (0: in the root component).
fn depth(assembly: &Assembly, occurrence: OccurrenceUid) -> usize {
    let mut n = 0;
    let mut component = assembly.occurrence(occurrence).map(|o| o.parent);
    while let Some(c) = component.filter(|c| !c.is_root()) {
        n += 1;
        component = only_placement_anywhere(assembly, c)
            .and_then(|o| assembly.occurrence(o))
            .map(|o| o.parent);
        if n > 64 {
            break;
        }
    }
    n
}

/// The last placement in the root component of the (one) occurrence
/// placing `component`; None for the root, and None where a component
/// on the way up is placed several times (no one placement in the root):
/// before, such a level was taken for the root, so an occurrence two
/// levels below a component placed several times was placed in its
/// parent by its path's placement less its parent's local one only, the
/// placement of the repeated level left in (mitcad#2492: the parts of a
/// printed circuit board's sensor modules, placed six times, were off by
/// the first module's placement turned by each module's own).
fn parent_world(assembly: &Assembly, out: &Captures, component: ComponentUid) -> Option<Transform> {
    if component.is_root() {
        return None;
    }
    let o = only_placement_anywhere(assembly, component)?;
    let x = assembly.occurrence(o)?;
    let local = out.final_placement(o, x.transform);
    if x.parent.is_root() {
        return Some(local);
    }
    parent_world(assembly, out, x.parent).map(|up| up.after(&local))
}

/// The one occurrence placing `component` anywhere, if there is one.
fn only_placement_anywhere(assembly: &Assembly, component: ComponentUid) -> Option<OccurrenceUid> {
    let mut found = assembly
        .occurrences
        .iter()
        .filter(|o| o.component == component);
    let first = found.next()?;
    found.next().is_none().then_some(first.uid)
}

/// The one occurrence placing `component` in `parent`, if there is one.
fn only_placement(
    assembly: &Assembly,
    component: ComponentUid,
    parent: ComponentUid,
) -> Option<OccurrenceUid> {
    let mut found = assembly
        .occurrences
        .iter()
        .filter(|o| o.component == component && o.parent == parent);
    let first = found.next()?;
    found.next().is_none().then_some(first.uid)
}

/// A position's path as Mitcad's occurrences, each placed in the
/// component of the one before (the first in the captured position's
/// component).
fn resolve(
    e: &Entry,
    components: &Components,
    assembly: &Assembly,
    learnt: &HashMap<String, OccurrenceUid>,
) -> Result<Vec<OccurrenceUid>, Unresolved> {
    if e.path.is_empty() {
        return Err(Unresolved::Why("a position names no occurrence".to_owned()));
    }
    let mut component = e.context;
    let mut path = Vec::new();
    for (k, id) in e.path.iter().enumerate() {
        let found = id
            .and_then(|o| components.occurrence(o))
            .or_else(|| e.guids.get(k).and_then(|g| learnt.get(g)).copied());
        let Some(o) = found.and_then(|o| assembly.occurrence(o)) else {
            let inside = path
                .last()
                .and_then(|o| assembly.occurrence(*o))
                .is_some_and(|o| components.is_inserted(o.component));
            return Err(if inside {
                Unresolved::Inside(path, e.guids.get(k..).unwrap_or_default().to_vec())
            } else if id.is_none() && e.unknown.contains(&k) {
                Unresolved::Gone
            } else {
                Unresolved::Why("a position of an occurrence not in the occurrence tree".to_owned())
            });
        };
        if o.parent != component {
            return Err(Unresolved::Why(format!(
                "a position of {}, which is not placed where its path says",
                assembly.occurrence_name(o.uid)
            )));
        }
        path.push(o.uid);
        component = o.component;
    }
    Ok(path)
}

/// Why a captured position's path is not one of this design's
/// occurrences ([`resolve`]).
enum Unresolved {
    Why(String),
    /// Inside a component of another document: the path's occurrences
    /// down to the one of that component, and the GUIDs of the levels
    /// inside it.
    Inside(Vec<OccurrenceUid>, Vec<String>),
    /// An occurrence of this design that no occurrence object of the file
    /// holds: one the design no longer has (mitcad#3003).
    Gone,
}

/// Why a captured position inside a component of another document is left
/// out of the replay.
pub(crate) const INSIDE: &str = "a position inside a component of another document";

/// The note of a captured position's positions of occurrences the design
/// no longer has ([`Captured::gone`]): not left out, the file's own
/// position places nothing either (mitcad#3003).
pub const NO_LONGER: &str =
    "a position of an occurrence no longer in the design (it places nothing in the file either)";
