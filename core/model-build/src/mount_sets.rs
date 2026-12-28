// SPDX-License-Identifier: MIT
//! The mounts of one operation (mitcad#7328; `reference/linked-designs.md`,
//! "The mounts of one operation"): what one Mount Component made, which the
//! timeline shows as one cell with its mounted components as a tree.
//!
//! - **`repeat`**: a Count set. Each copy's record names the first mount in
//!   its `set`, and the first's `mount` keeps the `repeat` (count and
//!   distance), so that the set is edited as one.
//! - **`pattern`**: the copies a pattern or a mirror of a mounted component
//!   made, with the mount they copy: a `set` whose first mount has no
//!   `repeat`.
//! - **`series`**: what one panel mounted one after the other (Shift+click
//!   on Mount), shafts put into holes (`mount_shaft.rs`) among them. Each
//!   mount keeps its own settings; their records name one series. A Count
//!   set or a pattern mounted in it is in it whole, by its first mount.
//!
//! The series is kept in the record's `spacing`, `{"series": "C5"}`, with
//! the component of its first mount: a MitCad from before mitcad#7328 reads
//! any value there, opens the design, edits the mount by its own record and
//! shows a cell for each, while a field it does not know would keep it from
//! opening the design. A mounted component has no spacing set of its own, so
//! the place is free.
//!
//! A mount that leaves its operation ([`leave`]) leaves the others joined:
//! a pattern stays one, a Count set stays one without its first or its last
//! mount, and a Count set that loses one from between becomes a series of
//! mounts at their own places, as its spacing is no longer even. Where the
//! first mount leaves, the next one takes its place. A mount left alone is
//! a single mount. Only records change: nothing is moved.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use crate::{BuildRecord, BuildRole};
use mitcad_model::assembly::{Assembly, ComponentDef};
use mitcad_model::ids::{ComponentUid, FeatureUid};

/// What joined the mounts of an operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountOperationKind {
    /// Count and Spacing along a profile's side.
    Repeat,
    /// A pattern or a mirror of a mounted component.
    Pattern,
    /// One panel's mounts, one after the other.
    Series,
}

impl MountOperationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Repeat => "repeat",
            Self::Pattern => "pattern",
            Self::Series => "series",
        }
    }
}

/// An operation that made two mounts or more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountOperation {
    pub kind: MountOperationKind,
    /// Its mounted components, the first mount first.
    pub mounts: Vec<ComponentUid>,
    /// The mounts between the first and the last of a Count set: without
    /// one of them the spacing of the others is no longer even.
    pub between: BTreeSet<ComponentUid>,
}

/// A mounted component's record.
fn mounted(def: &ComponentDef) -> Option<&BuildRecord> {
    def.build.as_ref().filter(|r| r.role == BuildRole::Mounted)
}

fn mounted_in(assembly: &Assembly, component: ComponentUid) -> Option<&BuildRecord> {
    assembly.component(component).and_then(mounted)
}

/// The first mount of the set a mount is in, itself when it is in none.
fn lead_of(component: ComponentUid, record: &BuildRecord) -> ComponentUid {
    record.set.unwrap_or(component)
}

/// The series a mount's record names.
fn series_of(record: &BuildRecord) -> Option<ComponentUid> {
    record
        .spacing
        .as_ref()?
        .get("series")?
        .as_str()?
        .parse()
        .ok()
}

fn name_series(record: &mut BuildRecord, series: Option<ComponentUid>) {
    record.spacing = series.map(|c| json!({"series": c.to_string()}));
}

/// A mounted component replaced by another (Replace Component): the series
/// `old` gave its name to is named by `new`.
pub(crate) fn rename_series(record: &mut BuildRecord, old: ComponentUid, new: ComponentUid) {
    if record.role == BuildRole::Mounted && series_of(record) == Some(old) {
        name_series(record, Some(new));
    }
}

/// The count and distance a Count set's first mount keeps.
fn repeat_of(record: &BuildRecord) -> Option<&Value> {
    record
        .mount
        .as_ref()?
        .get("repeat")
        .filter(|r| r.is_object())
}

/// A mount alone, a Count set or a pattern: its mounts, the first one
/// first, and what joins it to others.
struct Set {
    lead: ComponentUid,
    mounts: Vec<ComponentUid>,
    series: Option<ComponentUid>,
    /// The earliest of its mounts' joints, which tells when it was mounted:
    /// a mount edited and one whose component was replaced keep theirs.
    joint: Option<FeatureUid>,
}

impl Set {
    /// What its operation is known by: the series it is in, else its first
    /// mount.
    fn key(&self) -> ComponentUid {
        self.series.unwrap_or(self.lead)
    }
}

/// Every mount's set, in the order they were mounted, whatever the order
/// their components were made in.
fn sets_of(assembly: &Assembly) -> Vec<Set> {
    let mut sets: Vec<Set> = Vec::new();
    let mut places: BTreeMap<ComponentUid, usize> = BTreeMap::new();
    for def in &assembly.components {
        let Some(record) = mounted(def) else {
            continue;
        };
        let lead = lead_of(def.uid, record);
        let place = *places.entry(lead).or_insert_with(|| {
            sets.push(Set {
                lead,
                mounts: Vec::new(),
                series: None,
                joint: None,
            });
            sets.len() - 1
        });
        let set = &mut sets[place];
        // The first mount first, also when Replace made it the newest.
        if def.uid == lead {
            set.mounts.insert(0, def.uid);
        } else {
            set.mounts.push(def.uid);
        }
        set.series = set.series.or_else(|| series_of(record));
        set.joint = match (set.joint, record.joint) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
    // One without a joint last.
    sets.sort_by_key(|s| (s.joint.is_none(), s.joint));
    sets
}

/// The design's operations that made two mounts or more, in the order of
/// their first mounts. Read from the mounts' records in one pass.
pub fn mount_operations(assembly: &Assembly) -> Vec<MountOperation> {
    let sets = sets_of(assembly);
    let mut order: Vec<ComponentUid> = Vec::new();
    let mut joined: BTreeMap<ComponentUid, Vec<&Set>> = BTreeMap::new();
    for set in &sets {
        let key = set.key();
        joined
            .entry(key)
            .or_insert_with(|| {
                order.push(key);
                Vec::new()
            })
            .push(set);
    }
    let mut operations = Vec::new();
    for key in order {
        let sets = &joined[&key];
        let mounts: Vec<ComponentUid> = sets.iter().flat_map(|s| s.mounts.clone()).collect();
        if mounts.len() < 2 {
            continue;
        }
        let repeats = |set: &Set| {
            mounted_in(assembly, set.lead).is_some_and(|r| repeat_of(r).is_some())
                && set.mounts.len() > 1
        };
        let kind = match sets.as_slice() {
            [one] if repeats(one) => MountOperationKind::Repeat,
            [_] => MountOperationKind::Pattern,
            _ => MountOperationKind::Series,
        };
        let between = sets
            .iter()
            .filter(|s| repeats(s) && s.mounts.len() > 2)
            .flat_map(|s| s.mounts[1..s.mounts.len() - 1].iter().copied())
            .collect();
        operations.push(MountOperation {
            kind,
            mounts,
            between,
        });
    }
    operations
}

/// The operation a mount is in, when it made more than that one.
pub fn mount_operation(assembly: &Assembly, component: ComponentUid) -> Option<MountOperation> {
    mount_operations(assembly)
        .into_iter()
        .find(|o| o.mounts.contains(&component))
}

/// Joins the operation of the mount `component` to that of `with`, as a
/// series: the mounts of both stay as they are.
pub(crate) fn join(assembly: &mut Assembly, component: ComponentUid, with: ComponentUid) {
    let sets = sets_of(assembly);
    let set_with = |c: ComponentUid| sets.iter().find(|s| s.mounts.contains(&c));
    let (Some(own), Some(other)) = (set_with(component), set_with(with)) else {
        return;
    };
    if own.key() == other.key() {
        return;
    }
    let series = other.key();
    for first in [other.mounts[0], own.mounts[0]] {
        if let Some(record) = record_mut(assembly, first) {
            name_series(record, Some(series));
        }
    }
}

/// Joins the mount `component` alone to the operation of `with`, as a series
/// (mitcad#7457: a shaft, which is mounted again as itself and not as a
/// copy). One that is in it already stays as it is; one of another operation
/// leaves that one first.
pub(crate) fn join_alone(assembly: &mut Assembly, component: ComponentUid, with: ComponentUid) {
    let together = component == with
        || mount_operation(assembly, component).is_some_and(|o| o.mounts.contains(&with));
    if !together {
        leave(assembly, &BTreeSet::from([component]));
        join(assembly, component, with);
    }
}

fn record_mut(assembly: &mut Assembly, component: ComponentUid) -> Option<&mut BuildRecord> {
    assembly
        .component_mut(component)
        .and_then(|c| c.build.as_mut())
        .filter(|r| r.role == BuildRole::Mounted)
}

/// What a mount's record says of its set from now on.
fn put(
    assembly: &mut Assembly,
    component: ComponentUid,
    lead: Option<ComponentUid>,
    repeat: Option<Value>,
    series: Option<ComponentUid>,
) {
    let Some(record) = record_mut(assembly, component) else {
        return;
    };
    record.set = lead;
    name_series(record, series);
    if let Some(fields) = record.mount.as_mut().and_then(Value::as_object_mut) {
        match repeat {
            Some(repeat) => {
                fields.insert("repeat".to_owned(), repeat);
            }
            None => {
                fields.remove("repeat");
            }
        }
    }
}

/// Takes the mounts `leaving` out of their operations, each a mount of its
/// own; the others stay joined (see the module documentation). Only the
/// records of the operations they leave change.
pub(crate) fn leave(assembly: &mut Assembly, leaving: &BTreeSet<ComponentUid>) {
    let mut touched: BTreeSet<ComponentUid> = BTreeSet::new();
    for set in sets_of(assembly) {
        if !set.mounts.iter().any(|m| leaving.contains(m)) {
            continue;
        }
        touched.insert(set.key());
        let repeat = mounted_in(assembly, set.lead).and_then(repeat_of).cloned();
        for mount in set.mounts.iter().filter(|m| leaving.contains(m)) {
            put(assembly, *mount, None, None, None);
        }
        let places: Vec<usize> = (0..set.mounts.len())
            .filter(|k| !leaving.contains(&set.mounts[*k]))
            .collect();
        let rest: Vec<ComponentUid> = places.iter().map(|k| set.mounts[*k]).collect();
        let Some(first) = rest.first().copied() else {
            continue;
        };
        // One after the other as they were: none from between is gone.
        let even = places.windows(2).all(|p| p[1] == p[0] + 1);
        match repeat {
            _ if rest.len() == 1 => put(assembly, first, None, None, set.series),
            Some(repeat) if even => {
                let mut kept = repeat;
                kept["count"] = json!(rest.len());
                for mount in &rest {
                    if *mount == first {
                        put(assembly, first, None, Some(kept.clone()), set.series);
                    } else {
                        put(assembly, *mount, Some(first), None, None);
                    }
                }
            }
            // The spacing is broken: each at its own place, still joined.
            Some(_) => {
                let series = set.series.unwrap_or(first);
                touched.insert(series);
                for mount in &rest {
                    put(assembly, *mount, None, None, Some(series));
                }
            }
            None => {
                for mount in &rest {
                    if *mount == first {
                        put(assembly, first, None, None, set.series);
                    } else {
                        put(assembly, *mount, Some(first), None, None);
                    }
                }
            }
        }
    }
    // A series is named by its first mount, and one alone is none. A mount
    // that left is no longer in it, also when it had given it its name.
    let sets = sets_of(assembly);
    for key in touched {
        let firsts: Vec<ComponentUid> = sets
            .iter()
            .filter(|s| s.key() == key && !s.mounts.iter().any(|m| leaving.contains(m)))
            .map(|s| s.mounts[0])
            .collect();
        let series = firsts.first().copied().filter(|_| firsts.len() > 1);
        for first in firsts {
            if let Some(record) = record_mut(assembly, first) {
                name_series(record, series);
            }
        }
    }
}
