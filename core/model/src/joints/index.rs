// SPDX-License-Identifier: MIT
//! The joints, rigid groups and motion links in effect by what a solve
//! looks them up with (mitcad#7018): the joints on an occurrence, those of
//! a feature, the groups of an occurrence and the links of a joint. A
//! solve so reads the joints around what it moves, not every joint of the
//! design for each one it takes.
//!
//! The lists of [`JointsState`] stay what they are and in timeline order;
//! the index holds places in them. It follows the lists by itself: they
//! only grow (what is added is indexed at the next solve, and a lookup
//! before that reads the rest of the list itself), and what a rigid group
//! adds for its own hold only is taken away again with [`truncate`].
//!
//! The units that rigid joints hold to something fixed ([`held_units`],
//! mitcad#3001) are kept from solve to solve too: a solve never moves one,
//! so what a solve moves and the joints added since can only add to them.
//! Anything else that places occurrences forgets them
//! ([`JointIndex::forget_held`]).

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::Arc;

use super::{
    ActiveJoint, FlexGroup, JointKind, JointWork, JointsState, Unit, rests_where_it_is, unit_fixed,
    unit_of,
};
use crate::assembly::Assembly;
use crate::features::PlacementChange;
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::motion_links::ActiveLink;
use crate::transform::Transform;

/// The joints and groups of one component, by their places in the lists of
/// [`JointsState`], each list ascending.
#[derive(Clone, Default)]
struct InComponent {
    /// Its joints and constraint rows, those brought in through its
    /// flexible occurrences among them.
    joints: Vec<usize>,
    /// Those with a side at or below the occurrence each path from the
    /// component leads to.
    on: HashMap<Vec<OccurrenceUid>, Vec<usize>>,
    /// Its own (not brought in) by the occurrences placed in it that their
    /// sides are on.
    own: HashMap<OccurrenceUid, Vec<usize>>,
    /// Its joints (not constraint rows) by their feature.
    of: HashMap<FeatureUid, Vec<usize>>,
    /// Its rigid groups by their members.
    groups: HashMap<OccurrenceUid, Vec<usize>>,
}

/// The units of a component held as if grounded, and what they were found
/// from: they stay while only joints of the component are added.
#[derive(Clone)]
struct Held {
    /// The joints of other components, the groups and the links there were.
    others: [usize; 4],
    /// How many of the component's joints were gone through.
    joints: usize,
    units: HeldUnits,
}

/// Units a solve keeps where they are as if grounded ([`held_units`]).
pub(super) type HeldUnits = Arc<BTreeSet<Unit>>;

/// See the module documentation.
#[derive(Clone, Default)]
pub(crate) struct JointIndex {
    /// How much of `active`, `groups`, `flex_groups` and `links` is in it.
    active: usize,
    groups: usize,
    flex_groups: usize,
    links: usize,
    components: HashMap<ComponentUid, InComponent>,
    /// The rigid groups of flexible placements' parts by their members.
    flex_members: HashMap<OccurrenceUid, Vec<usize>>,
    /// The motion links by the joints they couple.
    coupled: HashMap<FeatureUid, Vec<usize>>,
    held: HashMap<ComponentUid, Held>,
    /// The solver's answers kept from recompute to recompute: the
    /// recompute puts its cache's here.
    pub(crate) work: Arc<JointWork>,
}

/// The index is made from the lists beside it: two states with the same
/// lists are the same.
impl PartialEq for JointIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl std::fmt::Debug for JointIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JointIndex")
    }
}

/// Puts `i` at the end of `list` unless it is there.
fn add(list: &mut Vec<usize>, i: usize) {
    if list.last() != Some(&i) {
        list.push(i);
    }
}

/// Takes `i` from the end of a key's list, if it is there.
fn take<K: std::hash::Hash + Eq + std::borrow::Borrow<Q>, Q: std::hash::Hash + Eq + ?Sized>(
    lists: &mut HashMap<K, Vec<usize>>,
    key: &Q,
    i: usize,
) {
    if let Some(list) = lists.get_mut(key)
        && list.last() == Some(&i)
    {
        list.pop();
    }
}

impl InComponent {
    fn add(&mut self, i: usize, joint: &ActiveJoint) {
        self.joints.push(i);
        for path in [&joint.a, &joint.b] {
            for k in 1..=path.len() {
                add(self.on.entry(path[..k].to_vec()).or_default(), i);
            }
            if joint.under.is_empty()
                && let Some(top) = path.first()
            {
                add(self.own.entry(*top).or_default(), i);
            }
        }
        if joint.row.is_none() {
            add(self.of.entry(joint.uid).or_default(), i);
        }
    }

    fn take(&mut self, i: usize, joint: &ActiveJoint) {
        if self.joints.last() == Some(&i) {
            self.joints.pop();
        }
        for path in [&joint.a, &joint.b] {
            for k in 1..=path.len() {
                take(&mut self.on, &path[..k], i);
            }
            if let Some(top) = path.first() {
                take(&mut self.own, top, i);
            }
        }
        take(&mut self.of, &joint.uid, i);
    }
}

impl JointIndex {
    /// Forgets the units held as if grounded: something other than a solve
    /// placed occurrences.
    pub(crate) fn forget_held(&mut self) {
        self.held.clear();
    }

    /// The joints and rows of `component` with a side on `unit` or below
    /// it, ascending.
    pub(super) fn joints_on(&self, component: ComponentUid, unit: &Unit) -> Vec<usize> {
        let Some(at) = self.components.get(&component) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut path = unit.under.clone();
        for member in &unit.members {
            path.truncate(unit.under.len());
            path.push(*member);
            if let Some(on) = at.on.get(path.as_slice()) {
                out.extend_from_slice(on);
            }
        }
        if unit.members.len() > 1 {
            out.sort_unstable();
            out.dedup();
        }
        out
    }

    /// How many joints and rows of `component` have a side on the
    /// occurrence `path` starts with.
    pub(super) fn count_on(&self, component: ComponentUid, path: &[OccurrenceUid]) -> usize {
        path.get(..1)
            .and_then(|top| self.components.get(&component)?.on.get(top))
            .map_or(0, Vec::len)
    }

    fn joints_of(&self, component: ComponentUid, joint: FeatureUid) -> &[usize] {
        self.components
            .get(&component)
            .and_then(|at| at.of.get(&joint))
            .map_or(&[], Vec::as_slice)
    }

    /// What the held units of `component` depend on besides its own joints.
    fn others(&self, component: ComponentUid) -> [usize; 4] {
        let own = self
            .components
            .get(&component)
            .map_or(0, |c| c.joints.len());
        [self.active - own, self.groups, self.flex_groups, self.links]
    }
}

/// Takes what was added to the lists since into the index.
pub(super) fn sync(joints: &mut JointsState) {
    let JointsState {
        active,
        groups,
        flex_groups,
        links,
        index,
        ..
    } = joints;
    for (i, joint) in active.iter().enumerate().skip(index.active) {
        index.work.visited(1);
        index
            .components
            .entry(joint.component)
            .or_default()
            .add(i, joint);
    }
    index.active = active.len();
    for (i, (_, component, members)) in groups.iter().enumerate().skip(index.groups) {
        let at = index.components.entry(*component).or_default();
        for member in members {
            add(at.groups.entry(*member).or_default(), i);
        }
    }
    index.groups = groups.len();
    for (i, (_, _, _, members)) in flex_groups.iter().enumerate().skip(index.flex_groups) {
        for member in members {
            add(index.flex_members.entry(*member).or_default(), i);
        }
    }
    index.flex_groups = flex_groups.len();
    for (i, link) in links.iter().enumerate().skip(index.links) {
        for joint in [link.a.0, link.b.0] {
            add(index.coupled.entry(joint).or_default(), i);
        }
    }
    index.links = links.len();
}

/// Takes the joints from `count` on out of effect again (a rigid group's
/// rows, in effect for its own hold only).
pub(super) fn truncate(joints: &mut JointsState, count: usize) {
    while joints.active.len() > count {
        let Some(joint) = joints.active.pop() else {
            break;
        };
        let i = joints.active.len();
        if i < joints.index.active {
            joints.index.active = i;
            joints.index.forget_held();
            if let Some(at) = joints.index.components.get_mut(&joint.component) {
                at.take(i, &joint);
            }
        }
    }
}

/// Whether a motion link in effect couples the joint.
pub(super) fn is_coupled(joints: &JointsState, joint: FeatureUid) -> bool {
    joints.index.coupled.contains_key(&joint)
        || joints
            .links
            .iter()
            .skip(joints.index.links)
            .any(|l| l.a.0 == joint || l.b.0 == joint)
}

/// See [`super::joined_in`].
pub(super) fn joined(
    joints: &JointsState,
    component: ComponentUid,
    members: &BTreeSet<OccurrenceUid>,
) -> bool {
    let on = |path: &[OccurrenceUid]| path.first().is_some_and(|f| members.contains(f));
    joints.index.components.get(&component).is_some_and(|at| {
        members
            .iter()
            .any(|m| at.own.get(m).is_some_and(|on| !on.is_empty()))
    }) || joints
        .active
        .iter()
        .skip(joints.index.active)
        .any(|j| j.component == component && j.under.is_empty() && (on(&j.a) || on(&j.b)))
}

/// `occurrence`, placed in `component`, with those rigid groups join it to:
/// the component's own, and with `within`, a chain of flexible occurrences
/// it is seen through, the groups on the parts of the end of that chain
/// ([`super::group_within`]).
pub(super) fn grouped(
    joints: &JointsState,
    within: &[OccurrenceUid],
    component: ComponentUid,
    occurrence: OccurrenceUid,
) -> BTreeSet<OccurrenceUid> {
    let mut members = BTreeSet::from([occurrence]);
    if joints.groups.is_empty() && joints.flex_groups.is_empty() {
        return members;
    }
    let index = &joints.index;
    let own = index.components.get(&component).map(|at| &at.groups);
    let through =
        |group: &FlexGroup| !within.is_empty() && !group.2.is_empty() && within.ends_with(&group.2);
    // The groups gone through: the component's own, those on chains.
    let mut seen = [BTreeSet::new(), BTreeSet::new()];
    let mut todo = vec![occurrence];
    while let Some(o) = todo.pop() {
        let mut join = |group: &[OccurrenceUid]| {
            for member in group {
                if members.insert(*member) {
                    todo.push(*member);
                }
            }
        };
        for &i in own.and_then(|groups| groups.get(&o)).into_iter().flatten() {
            if seen[0].insert(i) {
                join(&joints.groups[i].2);
            }
        }
        for (_, c, group) in joints.groups.iter().skip(index.groups) {
            if *c == component && group.contains(&o) {
                join(group);
            }
        }
        for &i in index.flex_members.get(&o).into_iter().flatten() {
            if through(&joints.flex_groups[i]) && seen[1].insert(i) {
                join(&joints.flex_groups[i].3);
            }
        }
        for group in joints.flex_groups.iter().skip(index.flex_groups) {
            if through(group) && group.3.contains(&o) {
                join(&group.3);
            }
        }
    }
    members
}

/// The top-level units of `component` that a solve keeps where they are
/// as if grounded (mitcad#3001): those that rigid joints in effect (no
/// motion at all, coupled by no motion link, neither one in effect nor one
/// of the solve's `new_links`) join to something fixed (the component's
/// own geometry, a grounded unit, one of `hold`, or a unit held so
/// before), at the placements where those joints hold. Such a unit cannot
/// move in any solve that keeps its joints holding, so it stops the solve
/// as a grounded unit does: a later joint on it moves only its other side,
/// and joints beyond it do not come into the solve. Only joints that hold
/// count, so one that does not is solved as before. A joint whose motions
/// are all driven holds nothing so: its driven values can change, and a
/// later joint that contradicts them fails naming it (the messages of
/// [`super::held_side`] take such joints too).
///
/// Those of a solve without `hold` and `new_links` are kept (see the
/// module documentation), and `hold` adds to them.
pub(super) fn held_units(
    assembly: &Assembly,
    joints: &mut JointsState,
    component: ComponentUid,
    (hold, new_links): (&[OccurrenceUid], &[ActiveLink]),
    placements: &BTreeMap<OccurrenceUid, Transform>,
) -> HeldUnits {
    sync(joints);
    let others = joints.index.others(component);
    let mut kept = joints
        .index
        .held
        .remove(&component)
        .filter(|held| held.others == others)
        .unwrap_or_else(|| Held {
            others,
            joints: 0,
            units: HeldUnits::default(),
        });
    let now: &JointsState = joints;
    let all: Vec<usize> = match now.index.components.get(&component) {
        Some(at) if new_links.is_empty() => at.joints.get(kept.joints..).unwrap_or_default(),
        Some(at) => &at.joints,
        None => &[],
    }
    .to_vec();
    let mut from = Growing {
        assembly,
        joints: now,
        component,
        hold: &[],
        new_links: &[],
        placements,
    };
    let units = if !new_links.is_empty() {
        // The joints they couple hold nothing: found anew (those kept are
        // brought up to date by the next solve without new links).
        (from.hold, from.new_links) = (hold, new_links);
        let mut units = BTreeSet::new();
        from.grow(all, &mut units);
        Arc::new(units)
    } else {
        kept.joints += all.len();
        if !all.is_empty() {
            from.grow(all, Arc::make_mut(&mut kept.units));
        }
        if hold.is_empty() {
            Arc::clone(&kept.units)
        } else {
            from.hold = hold;
            let on_held = (1..=hold.len())
                .filter_map(|k| unit_of(assembly, now, component, &hold[..k]))
                .flat_map(|unit| now.index.joints_on(component, &unit))
                .collect();
            let mut units = (*kept.units).clone();
            from.grow(on_held, &mut units);
            Arc::new(units)
        }
    };
    joints.index.held.insert(component, kept);
    units
}

/// What the held units are found from.
struct Growing<'a> {
    assembly: &'a Assembly,
    joints: &'a JointsState,
    component: ComponentUid,
    hold: &'a [OccurrenceUid],
    new_links: &'a [ActiveLink],
    placements: &'a BTreeMap<OccurrenceUid, Transform>,
}

impl Growing<'_> {
    /// Adds to `held` the units that the rigid joints `todo` hold to
    /// something fixed or held, and those that the joints on these hold in
    /// turn, breadth first.
    fn grow(&self, todo: Vec<usize>, held: &mut BTreeSet<Unit>) {
        let joints = self.joints;
        let mut todo = VecDeque::from(todo);
        while let Some(i) = todo.pop_front() {
            let j = &joints.active[i];
            joints.index.work.visited(1);
            if j.kind != JointKind::Rigid
                || j.row.is_some()
                || !j.under.is_empty()
                || !j.motions.is_empty()
                || is_coupled(joints, j.uid)
                || self
                    .new_links
                    .iter()
                    .any(|l| l.a.0 == j.uid || l.b.0 == j.uid)
            {
                continue;
            }
            let [ua, ub] =
                [&j.a, &j.b].map(|path| unit_of(self.assembly, joints, self.component, path));
            let fixed = |u: &Option<Unit>| {
                u.as_ref()
                    .is_none_or(|u| unit_fixed(self.assembly, u, self.hold) || held.contains(u))
            };
            let newly = match (fixed(&ua), fixed(&ub)) {
                (true, false) => ub,
                (false, true) => ua,
                _ => None,
            };
            let Some(unit) = newly.filter(|u| u.under.is_empty()) else {
                continue;
            };
            if !rests_where_it_is(j, self.placements, &joints.flexed) {
                continue;
            }
            todo.extend(joints.index.joints_on(self.component, &unit));
            held.insert(unit);
        }
    }
}

/// After a solve in `component` moved occurrences (`changes`): its held
/// units stay, and those the joints on what moved hold now are added. The
/// other components' are forgotten, as their joints may be on parts of
/// `component`; its own too where the solve did more than move
/// occurrences placed in it (`more`: parts of flexible occurrences moved,
/// or the solve held other units than the kept ones). Not to be called
/// where nothing moved: everything kept then stays.
pub(super) fn solved(
    assembly: &Assembly,
    joints: &mut JointsState,
    component: ComponentUid,
    changes: &[PlacementChange],
    more: bool,
    placements: &BTreeMap<OccurrenceUid, Transform>,
) {
    let kept = joints.index.held.remove(&component);
    joints.index.forget_held();
    let Some(mut kept) = kept.filter(|_| !more) else {
        return;
    };
    let members = changes
        .iter()
        .map(|c| match c {
            PlacementChange::Move(o, _) | PlacementChange::Set(o, _) => *o,
        })
        .collect();
    let moved = Unit {
        under: Vec::new(),
        members,
    };
    let now: &JointsState = joints;
    let on_moved = now.index.joints_on(component, &moved);
    Growing {
        assembly,
        joints: now,
        component,
        hold: &[],
        new_links: &[],
        placements,
    }
    .grow(on_moved, Arc::make_mut(&mut kept.units));
    joints.index.held.insert(component, kept);
}

/// A joint or row with the units its sides `a` and `b` are on.
pub(super) type WithUnits<'a> = (&'a ActiveJoint, [Option<Unit>; 2]);

/// The joints, rows and links a solve takes ([`cluster`]).
pub(super) struct Cluster {
    /// The joints and rows in effect, by their places, ascending.
    pub taken: Vec<usize>,
    /// The new ones, by their places among them, ascending.
    pub new: Vec<usize>,
    /// The motion links in effect, by their places, ascending.
    pub links: Vec<usize>,
    /// The joints that the links taken couple, with the flexible
    /// occurrences they are brought in through.
    pub linked: BTreeSet<(FeatureUid, Vec<OccurrenceUid>)>,
}

/// The joints and rows of `component` in effect that share moving units
/// with a solve's new ones, through each other and through motion links:
/// from the units the new ones move (`moving`) breadth first over the
/// joints on them, each unit a taken joint is on moving too unless it is
/// `fixed`. `new` are the new joints and rows with their units, all of
/// `new_links` are taken.
///
/// Rows a later Move or captured position moved off (mitcad#3727) are
/// left out: that feature keeps its effect, and a new joint or
/// constraint does not move the occurrences back onto them
/// (mitcad#4006: a set placing a nut housing pulled a frame and its
/// profiles millimetres back onto earlier rows a captured position had
/// moved them off).
pub(super) fn cluster(
    joints: &JointsState,
    component: ComponentUid,
    unit: &dyn Fn(&[OccurrenceUid]) -> Option<Unit>,
    fixed: &dyn Fn(&Option<Unit>) -> bool,
    moving: &[Unit],
    (new, new_links): (&[WithUnits<'_>], &[ActiveLink]),
) -> Cluster {
    let index = &joints.index;
    let mut taken = BTreeSet::new();
    let mut taken_new = BTreeSet::new();
    let mut links = BTreeSet::new();
    let mut linked: BTreeSet<(FeatureUid, Vec<OccurrenceUid>)> = BTreeSet::new();
    let mut moves: BTreeSet<Unit> = moving.iter().cloned().collect();
    // What was reached and not gone through: units, joints links couple.
    let mut units: VecDeque<Unit> = moving.iter().cloned().collect();
    let mut coupled: VecDeque<(FeatureUid, Vec<OccurrenceUid>)> = VecDeque::new();
    for link in new_links {
        for side in [(link.a.0, link.a_in.clone()), (link.b.0, link.b_in.clone())] {
            if linked.insert(side.clone()) {
                coupled.push_back(side);
            }
        }
    }
    loop {
        // The joints and rows on what was reached, with their units.
        let mut found: Vec<WithUnits<'_>> = Vec::new();
        if let Some(at) = units.pop_front() {
            for i in index.joints_on(component, &at) {
                let j = &joints.active[i];
                index.work.visited(1);
                if taken.contains(&i)
                    || j.row
                        .is_some_and(|r| joints.moved_off.contains_key(&(j.uid, r)))
                {
                    continue;
                }
                let sides = [unit(&j.a), unit(&j.b)];
                // (On a part below the unit that moves by itself.)
                if sides.iter().flatten().any(|u| *u == at) {
                    taken.insert(i);
                    found.push((j, sides));
                }
            }
            for (k, (j, sides)) in new.iter().enumerate() {
                if !taken_new.contains(&k) && sides.iter().flatten().any(|u| *u == at) {
                    taken_new.insert(k);
                    found.push((*j, sides.clone()));
                }
            }
        } else if let Some((uid, by)) = coupled.pop_front() {
            for &i in index.joints_of(component, uid) {
                let j = &joints.active[i];
                index.work.visited(1);
                if j.under == by && taken.insert(i) {
                    found.push((j, [unit(&j.a), unit(&j.b)]));
                }
            }
            for (k, (j, sides)) in new.iter().enumerate() {
                if j.row.is_none() && j.uid == uid && j.under == by && taken_new.insert(k) {
                    found.push((*j, sides.clone()));
                }
            }
        } else {
            break;
        }
        for (joint, sides) in found {
            for side in sides {
                if !fixed(&side)
                    && let Some(u) = side
                    && !moves.contains(&u)
                {
                    moves.insert(u.clone());
                    units.push_back(u);
                }
            }
            if joint.row.is_some() {
                continue;
            }
            for &k in index.coupled.get(&joint.uid).into_iter().flatten() {
                let link = &joints.links[k];
                let couples = (link.a.0 == joint.uid && link.a_in == joint.under)
                    || (link.b.0 == joint.uid && link.b_in == joint.under);
                if link.component != component || !couples || !links.insert(k) {
                    continue;
                }
                for side in [(link.a.0, link.a_in.clone()), (link.b.0, link.b_in.clone())] {
                    if linked.insert(side.clone()) {
                        coupled.push_back(side);
                    }
                }
            }
        }
    }
    Cluster {
        taken: taken.into_iter().collect(),
        new: taken_new.into_iter().collect(),
        links: links.into_iter().collect(),
        linked,
    }
}

/// A joint that alone holds a part of a solve's units to the rest
/// ([`cuts`]).
pub(super) struct Cut {
    /// The unit it hangs them on.
    pub on: usize,
    /// The units it cuts off, ascending.
    pub off: Vec<usize>,
    /// The joints on them and itself, ascending.
    pub joints: Vec<usize>,
}

/// The joints (`edges` between the units `0..n`) that each alone hold some
/// units to those of `anchor`, with every joint on these units `at_rest`
/// and every one of them able to hang (`can_hang`): the ones that cut off
/// the most, which nest in or are apart from the others, by how many units
/// they cut off, then in the edges' order. Units no anchor is joined to
/// count as cut off by each. One depth first search finds them all.
pub(super) fn cuts(
    n: usize,
    edges: &[(usize, usize)],
    anchor: &[bool],
    can_hang: &[bool],
    at_rest: &[bool],
) -> Vec<Cut> {
    // The anchors are one node, the search's root.
    const ROOT: usize = 0;
    let node = |v: usize| if anchor[v] { ROOT } else { v + 1 };
    let mut adjacent: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n + 1];
    // The joints on each unit that a hanging one may not have.
    let mut unrest = vec![0usize; n + 1];
    for (k, &(a, b)) in edges.iter().enumerate() {
        let (x, y) = (node(a), node(b));
        if !at_rest[k] {
            unrest[x] += 1;
            unrest[y] += 1;
        }
        if x != y {
            adjacent[x].push((k, y));
            adjacent[y].push((k, x));
        }
    }
    // Each node's place in the order the search reaches them (its subtree
    // follows it there), the lowest place its subtree is joined to, and
    // the edge it was reached by.
    let mut place = vec![usize::MAX; n + 1];
    let mut low = vec![usize::MAX; n + 1];
    let mut order: Vec<usize> = Vec::with_capacity(n + 1);
    let mut end = vec![0usize; n + 1];
    let mut by: Vec<Option<usize>> = vec![None; n + 1];
    let mut stack: Vec<(usize, usize)> = vec![(ROOT, 0)];
    place[ROOT] = 0;
    low[ROOT] = 0;
    order.push(ROOT);
    while let Some(&(v, next)) = stack.last() {
        if let Some(&(k, w)) = adjacent[v].get(next) {
            if let Some(top) = stack.last_mut() {
                top.1 += 1;
            }
            if by[v] == Some(k) {
                continue;
            }
            if place[w] == usize::MAX {
                place[w] = order.len();
                low[w] = place[w];
                order.push(w);
                by[w] = Some(k);
                stack.push((w, 0));
            } else {
                low[v] = low[v].min(place[w]);
            }
            continue;
        }
        stack.pop();
        end[v] = order.len();
        if let Some(&(parent, _)) = stack.last() {
            low[parent] = low[parent].min(low[v]);
        }
    }
    // Units no anchor reaches: cut off by every joint.
    let apart: Vec<usize> = (0..n)
        .filter(|v| !anchor[*v] && place[v + 1] == usize::MAX)
        .collect();
    if apart.iter().any(|v| !can_hang[*v] || unrest[v + 1] > 0) {
        return Vec::new();
    }
    // How many of the first units in the search's order cannot hang.
    let mut unable = Vec::with_capacity(order.len() + 1);
    unable.push(0usize);
    for &v in &order {
        let hangs = v != ROOT && can_hang[v - 1] && unrest[v] == 0;
        unable.push(unable[unable.len() - 1] + usize::from(!hangs));
    }
    // (The joint, the node below it.) A unit's own joints are at rest
    // where it hangs, so its cutting joint is too.
    let mut found: Vec<(usize, usize)> = order
        .iter()
        .filter_map(|&v| Some((by[v]?, v)))
        .filter(|&(_, v)| low[v] == place[v] && unable[end[v]] == unable[place[v]])
        .collect();
    found.sort_by_key(|&(k, v)| (std::cmp::Reverse(end[v] - place[v]), k));
    let mut gone = vec![false; order.len()];
    let mut below: Vec<Option<usize>> = vec![None; n];
    let mut out: Vec<Cut> = Vec::new();
    for (k, v) in found {
        if gone[place[v]] || (!apart.is_empty() && !out.is_empty()) {
            continue;
        }
        gone[place[v]..end[v]].fill(true);
        let mut off: Vec<usize> = order[place[v]..end[v]].iter().map(|w| w - 1).collect();
        off.extend_from_slice(&apart);
        off.sort_unstable();
        for w in &off {
            below[*w] = Some(out.len());
        }
        let (a, b) = edges[k];
        out.push(Cut {
            on: if off.binary_search(&a).is_ok() { b } else { a },
            off,
            joints: Vec::new(),
        });
    }
    for (k, &(a, b)) in edges.iter().enumerate() {
        if let Some(cut) = below[a].or(below[b]) {
            out[cut].joints.push(k);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::cuts;

    /// [`cuts`] as one search per joint finds them: what each joint at rest
    /// cuts off from the anchors, the largest groups first.
    fn searched(
        n: usize,
        edges: &[(usize, usize)],
        anchor: &[bool],
        can_hang: &[bool],
        at_rest: &[bool],
    ) -> Vec<(usize, Vec<usize>, Vec<usize>)> {
        let mut found = Vec::new();
        for (k, &(a, b)) in edges.iter().enumerate() {
            if a == b || !at_rest[k] {
                continue;
            }
            let mut reached = anchor.to_vec();
            loop {
                let before = reached.clone();
                for (m, &(x, y)) in edges.iter().enumerate() {
                    if m != k && (reached[x] || reached[y]) {
                        (reached[x], reached[y]) = (true, true);
                    }
                }
                if reached == before {
                    break;
                }
            }
            if reached[a] == reached[b] {
                continue;
            }
            let on = if reached[a] { a } else { b };
            let off: Vec<usize> = (0..n).filter(|v| !reached[*v]).collect();
            let joints: Vec<usize> = (0..edges.len())
                .filter(|m| *m == k || !reached[edges[*m].0] || !reached[edges[*m].1])
                .collect();
            if off.iter().all(|v| can_hang[*v]) && joints.iter().all(|m| at_rest[*m]) {
                found.push((on, off, joints));
            }
        }
        found.sort_by_key(|(_, off, _)| std::cmp::Reverse(off.len()));
        let mut taken = vec![false; n];
        found.retain(|(_, off, _)| {
            let free = !off.iter().any(|v| taken[*v]);
            if free {
                off.iter().for_each(|v| taken[*v] = true);
            }
            free
        });
        found
    }

    /// The one search finds what a search per joint finds, in the same
    /// order: loops, joints beside each other, joints within a unit, units
    /// no anchor reaches, joints not at rest and units that cannot hang.
    #[test]
    fn one_search_finds_the_hanging_units() {
        let mut seed = 7018_u64;
        let mut next = |below: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % below
        };
        let mut hanging = 0;
        for _ in 0..3000 {
            let n = 2 + next(9);
            let mut edges = Vec::new();
            for v in 1..n {
                // Mostly a tree, with some units left out.
                if next(12) > 0 {
                    edges.push((next(v), v));
                }
            }
            for _ in 0..next(3) {
                edges.push((next(n), next(n)));
            }
            let anchor: Vec<bool> = (0..n).map(|v| v == 0 || next(6) == 0).collect();
            let can_hang: Vec<bool> = (0..n).map(|v| v > 0 && next(10) > 0).collect();
            let at_rest: Vec<bool> = edges.iter().map(|_| next(10) > 0).collect();
            let expected = searched(n, &edges, &anchor, &can_hang, &at_rest);
            let found: Vec<_> = cuts(n, &edges, &anchor, &can_hang, &at_rest)
                .into_iter()
                .map(|cut| (cut.on, cut.off, cut.joints))
                .collect();
            assert_eq!(
                found, expected,
                "{edges:?} {anchor:?} {can_hang:?} {at_rest:?}"
            );
            hanging += found.len();
        }
        assert!(hanging > 1000, "{hanging}");
    }
}
