// SPDX-License-Identifier: MIT
//! The three-way merge of a profile's settings by key (mitcad#1959): what
//! this computer last synced (`base`), what it has now (`mine`) and what
//! the profile holds now (`theirs`). A key changed on one side only takes
//! that side's value; a key changed on both keeps this computer's, whose
//! change is the fresh one. A key the organization's profile locks always
//! takes the profile's value.
//!
//! A missing key is a setting at its default. `base` holds `null` for a key
//! that was synced at its default, so that a key it does not have at all is
//! one this computer never synced: its category was just turned on, or a
//! newer MitCad brought the setting.
//!
//! A setting stored at its default is as good as a missing one: Preferences'
//! OK stores the settings of its pages also when the user changed none of
//! them, which is no change of this computer's (mitcad#6355).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

/// Settings by key; `null` stands for the default.
pub type Values = BTreeMap<String, Value>;

/// What a merge decided.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Merge {
    /// What the profile and this computer hold after it: the next `base`.
    pub merged: Values,
    /// This computer's changes the profile lacks (`null`: back to the
    /// default).
    pub push: Values,
    /// The profile's changes this computer lacks (`null`: back to the
    /// default).
    pub take: Values,
    /// Keys changed on both sides: this computer's change won.
    pub both: Vec<String>,
    /// Keys changed here that the organization's profile locks: the change
    /// is taken back.
    pub refused: Vec<String>,
}

/// How a key that this computer never synced is settled when both sides
/// differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unknown {
    /// The key belongs to an open set (a shortcut): no entry in `base`
    /// means it was at its default, so a difference is a change.
    Default,
    /// The profile's value when it has one, else this computer's.
    TheirsIfSet,
    /// The profile's, also when it is the default.
    Theirs,
}

fn at<'a>(values: &'a Values, key: &str) -> &'a Value {
    values.get(key).unwrap_or(&Value::Null)
}

/// Whether two values are the same setting (numbers by their value).
pub fn same(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(a), Some(b)) => a == b || (a - b).abs() <= f64::EPSILON * a.abs().max(b.abs()),
        _ => a == b,
    }
}

/// `same` tells whether two values of a key are the same setting (a stored
/// default is as good as none: [`super::values::Likeness`]).
pub fn merge(
    base: &Values,
    mine: &Values,
    theirs: &Values,
    same: impl Fn(&str, &Value, &Value) -> bool,
    locked: impl Fn(&str) -> bool,
    unknown: impl Fn(&str) -> Unknown,
) -> Merge {
    let mut out = Merge::default();
    let keys: BTreeSet<&String> = base
        .keys()
        .chain(mine.keys())
        .chain(theirs.keys())
        .collect();
    for key in keys {
        let (m, t) = (at(mine, key), at(theirs, key));
        let was = base.get(key);
        if same(key, m, t) {
            out.merged.insert(key.clone(), t.clone());
            continue;
        }
        let changed_here = was.is_some_and(|was| !same(key, was, m));
        let take = if locked(key) {
            if changed_here {
                out.refused.push(key.clone());
            }
            true
        } else {
            match was {
                Some(was) => same(key, was, m),
                None => match unknown(key) {
                    Unknown::Default => same(key, m, &Value::Null),
                    Unknown::TheirsIfSet => !t.is_null(),
                    Unknown::Theirs => true,
                },
            }
        };
        if take {
            out.take.insert(key.clone(), t.clone());
            out.merged.insert(key.clone(), t.clone());
        } else {
            let was = was.unwrap_or(&Value::Null);
            if !same(key, was, t) {
                out.both.push(key.clone());
            }
            out.push.insert(key.clone(), m.clone());
            out.merged.insert(key.clone(), m.clone());
        }
    }
    out
}

/// Whether `locks` (a key, or a group ending in `/*`) lock a key or a
/// file's path, as the service reads them.
pub fn is_locked(key: &str, locks: &[String]) -> bool {
    locks.iter().any(|lock| match lock.strip_suffix("/*") {
        Some(group) => key
            .strip_prefix(group)
            .is_some_and(|rest| rest.starts_with('/')),
        None => lock == key,
    })
}
