// SPDX-License-Identifier: MIT
//! The components inside a replaced component and inside its replacement
//! (mitcad#4154): a board's footprints, a linked design's components.
//!
//! - [`InnerMap`] pairs each occurrence inside the replaced component with
//!   the replacement's: of the same reference (the footprint's reference,
//!   `R1`, the component's name in its design) at the same place, else of
//!   the same reference, else at the same place. What joins to a footprint
//!   of the replaced board follows to the same footprint of the new one.
//! - [`take_back_names`]: the components an insert made inside the
//!   replacement were numbered (`R1 (1)`) while the replaced component's
//!   still had their names; once those are gone, they take the names back.
//!   A name still used elsewhere keeps its number.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::assembly::{Assembly, Occurrence};
use crate::document::DocState;
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::properties::PropertyOwner;
use crate::transform::Transform;

use super::{ReplaceMatch, TOLERANCE};

/// How far apart two entries of placements' rotation parts may be and
/// still be the same.
const ROTATION: f64 = 1e-6;

/// A name without the number a free name adds (`R1 (1)` → `R1`).
pub(super) fn unnumbered(name: &str) -> &str {
    name.strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" ("))
        .filter(|(_, k)| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
        .map_or(name, |(base, _)| base)
}

/// A component's reference: its name in the linked design or board it is
/// part of (a footprint's reference, `R1`), else its own name.
fn reference(a: &Assembly, component: ComponentUid) -> String {
    a.linked_in(component)
        .and_then(|top| a.component(top)?.link.as_ref()?.tree.as_ref())
        .and_then(|tree| tree.components.iter().find(|c| c.component == component))
        .map(|c| c.name.clone())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| a.name(component))
}

/// Two placements the same, within the design's tolerance.
fn same_placement(a: &Transform, b: &Transform) -> bool {
    (0..3).all(|i| (a.translation[i] - b.translation[i]).abs() <= TOLERANCE)
        && (0..3).all(|i| (0..3).all(|j| (a.linear[i][j] - b.linear[i][j]).abs() <= ROTATION))
}

/// The occurrences inside a replaced component, each with the
/// replacement's that takes what joins to it.
pub(super) struct InnerMap {
    /// By the replacement's component an old occurrence's counterpart is
    /// placed in and the old occurrence: the counterpart, and how it was
    /// matched.
    pairs: HashMap<(ComponentUid, OccurrenceUid), (OccurrenceUid, ReplaceMatch)>,
}

impl InnerMap {
    /// The occurrences inside `old` paired with those inside `new`, at
    /// every depth.
    pub(super) fn new(a: &Assembly, old: ComponentUid, new: ComponentUid) -> Self {
        let mut pairs = HashMap::new();
        let mut seen: BTreeSet<(ComponentUid, ComponentUid)> = BTreeSet::new();
        let mut todo = vec![(old, new)];
        while let Some((from, to)) = todo.pop() {
            if !seen.insert((from, to)) {
                continue;
            }
            let paired: Vec<(OccurrenceUid, OccurrenceUid, ReplaceMatch)> = if from == to {
                // The same component inside both: its own occurrences.
                a.children(from)
                    .map(|o| (o.uid, o.uid, ReplaceMatch::Name))
                    .collect()
            } else {
                pair_children(a, from, to)
            };
            for (o, n, how) in paired {
                pairs.insert((to, o), (n, how));
                let of = |uid: OccurrenceUid| a.occurrence(uid).map(|o| o.component);
                if let (Some(c), Some(d)) = (of(o), of(n)) {
                    todo.push((c, d));
                }
            }
        }
        Self { pairs }
    }

    /// The path inside the replacement for `tail`, a path inside the
    /// replaced component, and how it was matched: by place when any of its
    /// occurrences was; None when one has no counterpart.
    pub(super) fn path(
        &self,
        a: &Assembly,
        new: ComponentUid,
        tail: &[OccurrenceUid],
    ) -> Option<(Vec<OccurrenceUid>, ReplaceMatch)> {
        let mut parent = new;
        let mut how = ReplaceMatch::Name;
        let mut path = Vec::with_capacity(tail.len());
        for old in tail {
            let (uid, matched) = *self.pairs.get(&(parent, *old))?;
            if matched == ReplaceMatch::Geometry {
                how = ReplaceMatch::Geometry;
            }
            path.push(uid);
            parent = a.occurrence(uid)?.component;
        }
        (!path.is_empty()).then_some((path, how))
    }
}

/// The occurrences in `from` paired with those in `to`: of the same
/// reference at the same place, of the same reference (the counterpart of
/// the same number first, then in order), then of any at the same place.
/// A reference numbered as a free name is (`Bolt (1)`) is the same as the
/// name without the number when nothing has the name itself. Each
/// occurrence is paired once.
fn pair_children(
    a: &Assembly,
    from: ComponentUid,
    to: ComponentUid,
) -> Vec<(OccurrenceUid, OccurrenceUid, ReplaceMatch)> {
    let olds: Vec<&Occurrence> = a.children(from).collect();
    let mut news: Vec<&Occurrence> = a.children(to).collect();
    news.sort_by_key(|o| o.number);
    let names: HashMap<ComponentUid, String> = olds
        .iter()
        .chain(&news)
        .map(|o| (o.component, reference(a, o.component)))
        .collect();
    let same = |o: &Occurrence, n: &Occurrence| names[&o.component] == names[&n.component];
    let alike = |o: &Occurrence, n: &Occurrence| {
        unnumbered(&names[&o.component]) == unnumbered(&names[&n.component])
    };
    let placed = |o: &Occurrence, n: &Occurrence| same_placement(&o.transform, &n.transform);
    type Rule<'r> = (&'r dyn Fn(&Occurrence, &Occurrence) -> bool, ReplaceMatch);
    let at_place_same = |o: &Occurrence, n: &Occurrence| same(o, n) && placed(o, n);
    let at_place_alike = |o: &Occurrence, n: &Occurrence| alike(o, n) && placed(o, n);
    let rules: [Rule<'_>; 5] = [
        (&at_place_same, ReplaceMatch::Name),
        (&at_place_alike, ReplaceMatch::Name),
        (&same, ReplaceMatch::Name),
        (&alike, ReplaceMatch::Name),
        (&placed, ReplaceMatch::Geometry),
    ];
    let mut taken: BTreeSet<OccurrenceUid> = BTreeSet::new();
    let mut done: BTreeSet<OccurrenceUid> = BTreeSet::new();
    let mut out = Vec::new();
    for (rule, how) in rules {
        for o in &olds {
            if done.contains(&o.uid) {
                continue;
            }
            let free = |n: &&&Occurrence| !taken.contains(&n.uid) && rule(o, n);
            let found = news
                .iter()
                .filter(free)
                .find(|n| n.number == o.number)
                .or_else(|| news.iter().find(free));
            if let Some(n) = found {
                taken.insert(n.uid);
                done.insert(o.uid);
                out.push((o.uid, n.uid, how));
            }
        }
    }
    out
}

impl InnerMap {
    /// Each component inside the replacement with the name of the one
    /// inside the replaced component it stands for (the counterpart of one
    /// of its occurrences), before the replaced one goes.
    pub(super) fn names(&self, a: &Assembly) -> Vec<(ComponentUid, String)> {
        let component = |uid: &OccurrenceUid| a.occurrence(*uid).map(|o| o.component);
        let mut out: Vec<(ComponentUid, String)> = self
            .pairs
            .iter()
            .filter_map(|((_, old), (new, _))| {
                let (from, to) = (component(old)?, component(new)?);
                (from != to).then(|| (to, a.name(from)))
            })
            .collect();
        // One name each, the same whatever the order of the pairs.
        out.sort();
        out.dedup_by_key(|(c, _)| *c);
        out
    }

    /// Each component and occurrence inside the replacement with the one
    /// inside the replaced component whose stored properties it takes when
    /// only the options change (mitcad#8163): the one of the same reference,
    /// never another part at the same place.
    pub(super) fn property_owners(&self, a: &Assembly) -> BTreeMap<PropertyOwner, PropertyOwner> {
        let component = |uid: OccurrenceUid| {
            a.occurrence(uid)
                .map(|o| PropertyOwner::Component(o.component))
        };
        let mut out = BTreeMap::new();
        for ((_, old), (new, how)) in &self.pairs {
            if *how != ReplaceMatch::Name {
                continue;
            }
            let occurrences = (
                Some(PropertyOwner::Occurrence(*old)),
                Some(PropertyOwner::Occurrence(*new)),
            );
            for pair in [occurrences, (component(*old), component(*new))] {
                if let (Some(from), Some(to)) = pair
                    && from != to
                {
                    // One each, the same whatever the order of the pairs.
                    let kept = out.entry(to).or_insert(from);
                    *kept = from.min(*kept);
                }
            }
        }
        out
    }
}

impl InnerMap {
    /// Each path inside `old` (see [`inner_paths`]) with the path inside
    /// `new` it goes to (mitcad#4178); those without a counterpart are left
    /// out.
    pub(super) fn paths(
        &self,
        a: &Assembly,
        old: ComponentUid,
        new: ComponentUid,
    ) -> HashMap<Vec<OccurrenceUid>, Vec<OccurrenceUid>> {
        inner_paths(a, old)
            .into_iter()
            .filter_map(|tail| {
                let (path, _) = self.path(a, new, &tail)?;
                Some((tail, path))
            })
            .collect()
    }
}

/// Each component of the replacement, `new` and those inside it, with the
/// one of the replaced component whose place it takes (mitcad#7607): `new`
/// that of `old`, one inside it that of the component it is paired with
/// ([`InnerMap`]), and one without a counterpart that of `old` too.
pub(super) fn stand_ins(
    a: &Assembly,
    old: ComponentUid,
    new: ComponentUid,
) -> Vec<(ComponentUid, ComponentUid)> {
    let component = |uid: &OccurrenceUid| a.occurrence(*uid).map(|o| o.component);
    let mut paired: BTreeMap<ComponentUid, ComponentUid> = BTreeMap::new();
    for ((_, from), (to, _)) in &InnerMap::new(a, old, new).pairs {
        if let (Some(from), Some(to)) = (component(from), component(to)) {
            // One each, the same whatever the order of the pairs.
            let kept = paired.entry(to).or_insert(from);
            *kept = from.min(*kept);
        }
    }
    paired.insert(new, old);
    super::subtree(a, new)
        .into_iter()
        .map(|c| (c, paired.get(&c).copied().unwrap_or(old)))
        .collect()
}

/// Every occurrence path inside `component` from one of the occurrences
/// placed in it down (`O7`, `O7/O9`), sorted (mitcad#4178).
pub(super) fn inner_paths(a: &Assembly, component: ComponentUid) -> Vec<Vec<OccurrenceUid>> {
    let mut out = Vec::new();
    let mut todo: Vec<(ComponentUid, Vec<OccurrenceUid>, Vec<ComponentUid>)> =
        vec![(component, Vec::new(), vec![component])];
    while let Some((parent, path, above)) = todo.pop() {
        for o in a.children(parent) {
            let mut here = path.clone();
            here.push(o.uid);
            // A design never holds itself; a damaged one stops here.
            if !above.contains(&o.component) {
                let mut chain = above.clone();
                chain.push(o.component);
                todo.push((o.component, here.clone(), chain));
            }
            out.push(here);
        }
    }
    out.sort();
    out
}

/// The components that go when `old` is removed (mitcad#4178): it and the
/// components inside it placed nowhere else.
pub(super) fn going(a: &Assembly, old: ComponentUid) -> BTreeSet<ComponentUid> {
    let mut inside: BTreeSet<ComponentUid> = BTreeSet::new();
    for path in inner_paths(a, old) {
        if let Some(o) = path.last().and_then(|uid| a.occurrence(*uid)) {
            inside.insert(o.component);
        }
    }
    let mut going = BTreeSet::from([old]);
    loop {
        let more: Vec<ComponentUid> = inside
            .iter()
            .copied()
            .filter(|c| !going.contains(c))
            .filter(|c| a.occurrences_of(*c).all(|o| going.contains(&o.parent)))
            .collect();
        if more.is_empty() {
            return going;
        }
        going.extend(more);
    }
}

/// The components the replacement made inside it (not among `before`),
/// each named as the one it stands for (`held`, [`InnerMap::names`]) but
/// numbered (`R1 (1)`) because that one still had the name, take the name
/// back when it is free now that the replaced component went. A name that
/// is still used elsewhere keeps its number.
pub(super) fn take_back_names(
    state: &mut DocState,
    held: &[(ComponentUid, String)],
    before: &BTreeSet<ComponentUid>,
) {
    for (c, kept) in held {
        if before.contains(c) {
            continue;
        }
        let Some(name) = state.assembly.component(*c).map(|d| d.name.clone()) else {
            continue;
        };
        if name == *kept
            || unnumbered(&name) != unnumbered(kept)
            || state.check_component_name(kept, *c).is_err()
        {
            continue;
        }
        if let Some(def) = state.assembly.component_mut(*c) {
            def.name.clone_from(kept);
        }
    }
}
