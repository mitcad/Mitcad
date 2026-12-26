// SPDX-License-Identifier: MIT
//! Which profile regions of a sketch the features after it use
//! (mitcad#232, mitcad#252, mitcad#6467), for what a clean up of its
//! projections may take away and for the warnings about regions whose names
//! change.
//!
//! A region's key (`r{c1}`, `r{c1[c4,c2],…}`) names curves of its sketch and
//! not the sketch, and curves are numbered from 1 in every sketch, so the
//! first circles of two sketches bound regions of the same key. A feature
//! uses a region of the sketch where its definition
//!
//! - refers to it as a profile: an object with the `sketch` and the
//!   `region`;
//! - names a face or an edge made from it (`F4:end(r{c1})`): the key in
//!   the name of a face whose feature takes a profile from the sketch.

use std::collections::BTreeSet;

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use serde_json::Value;

/// A later feature: its uid, its name and its definition as JSON.
type Later = (FeatureUid, String, Value);

/// The features after `sketch`, each with the keys of the sketch's regions
/// it uses.
pub(super) fn region_uses<K: Kernel>(
    doc: &Document<K>,
    sketch: FeatureUid,
) -> Vec<(String, BTreeSet<String>)> {
    let params = doc.parameters();
    let later: Vec<Later> = doc
        .features()
        .skip_while(|e| e.uid != sketch)
        .skip(1)
        .map(|entry| {
            let def = entry
                .def
                .map_params(&mut |_, id| Ok::<_, ()>(params.name(*id)))
                .ok()
                .and_then(|def| serde_json::to_value(&def).ok())
                .unwrap_or_default();
            (entry.uid, entry.name.clone(), def)
        })
        .collect();
    uses(later, sketch)
}

fn uses(later: Vec<Later>, sketch: FeatureUid) -> Vec<(String, BTreeSet<String>)> {
    let sketch = sketch.to_string();
    let users: BTreeSet<FeatureUid> = later
        .iter()
        .filter(|(_, _, def)| {
            let mut profiles = Profiles::default();
            profiles.read(def, &sketch);
            profiles.region || (profiles.sketch && !profiles.other)
        })
        .map(|(uid, _, _)| *uid)
        .collect();
    later
        .into_iter()
        .map(|(_, name, def)| {
            let mut keys = BTreeSet::new();
            collect(&def, &sketch, &users, &mut keys);
            (name, keys)
        })
        .collect()
}

/// What a definition takes of a sketch.
#[derive(Default)]
struct Profiles {
    /// A region of it.
    region: bool,
    /// A region of another sketch.
    other: bool,
    /// Anything of it (a feature that keeps its profile in another form).
    sketch: bool,
}

impl Profiles {
    fn read(&mut self, def: &Value, sketch: &str) {
        match def {
            Value::Object(fields) => {
                if let Some(of) = fields.get("sketch").and_then(Value::as_str) {
                    self.sketch |= of == sketch;
                    if fields.get("region").is_some_and(Value::is_string) {
                        self.region |= of == sketch;
                        self.other |= of != sketch;
                    }
                }
                fields.values().for_each(|v| self.read(v, sketch));
            }
            Value::Array(items) => items.iter().for_each(|v| self.read(v, sketch)),
            _ => {}
        }
    }
}

/// The keys of the regions of `sketch` a definition refers to or names;
/// `users` are the features that take profiles from it.
fn collect(def: &Value, sketch: &str, users: &BTreeSet<FeatureUid>, keys: &mut BTreeSet<String>) {
    match def {
        Value::Object(fields) => {
            if fields.get("sketch").and_then(Value::as_str) == Some(sketch)
                && let Some(region) = fields.get("region").and_then(Value::as_str)
            {
                keys.insert(region.to_owned());
            }
            for value in fields.values() {
                collect(value, sketch, users, keys);
            }
        }
        Value::Array(items) => {
            for value in items {
                collect(value, sketch, users, keys);
            }
        }
        Value::String(text) => named(text, users, keys),
        _ => {}
    }
}

/// The region keys in the names of faces of `users` in `text`, at any depth
/// (`F7:fillet(E{F4:end(r{c1})|F4:side(c1)})`).
fn named(text: &str, users: &BTreeSet<FeatureUid>, keys: &mut BTreeSet<String>) {
    let mut from = 0;
    while let Some(found) = text[from..].find("(r{") {
        let open = from + found;
        let key = &text[open + 1..];
        let Some(end) = closing(key) else {
            return;
        };
        if maker(&text[..open]).is_some_and(|f| users.contains(&f)) {
            keys.insert(key[..end].to_owned());
        }
        // A key may name faces itself (a region a face's edge bounds).
        from = open + 1;
    }
}

/// Where the braces that open first in `text` are closed (past the brace).
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0_usize;
    for (at, c) in text.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(at + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The feature of the face name that ends `before` (`…|F4:end`).
fn maker(before: &str) -> Option<FeatureUid> {
    let (head, _role) = before.rsplit_once(':')?;
    let number = head.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    let start = head[..number].strip_suffix('F')?.len();
    head[start..].parse().ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn later(uid: u64, def: Value) -> Later {
        (FeatureUid(uid), format!("Feature{uid}"), def)
    }

    fn keys(found: &[(String, BTreeSet<String>)], uid: u64) -> Vec<&str> {
        let name = format!("Feature{uid}");
        let (_, keys) = found.iter().find(|(n, _)| *n == name).expect("listed");
        keys.iter().map(String::as_str).collect()
    }

    /// F3 and F4 are sketches with a circle c1 each; F5 extrudes F3's
    /// region, F6 F4's.
    #[test]
    fn a_region_counts_only_for_its_own_sketch() {
        let extrude = |sketch: &str| json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": "r{c1}"}]});
        let fillet =
            |face: &str| json!({"type": "fillet", "edges": [format!("E{{{face}|F5:side(c1)}}")]});
        let features = || {
            vec![
                later(5, extrude("F3")),
                later(6, extrude("F4")),
                later(7, fillet("F5:end(r{c1})")),
                later(8, fillet("F6:end(r{c1})#1")),
                later(
                    9,
                    json!({"face": "F7:fillet(E{F5:end(r{c1})|F5:side(c1)})"}),
                ),
            ]
        };
        let of = |sketch: u64| uses(features(), FeatureUid(sketch));
        for (sketch, users) in [(3, [5, 7, 9].as_slice()), (4, [6, 8].as_slice())] {
            let found = of(sketch);
            for uid in 5..=9 {
                let expected: &[&str] = if users.contains(&uid) {
                    &["r{c1}"]
                } else {
                    &[]
                };
                assert_eq!(keys(&found, uid), expected, "F{uid} of F{sketch}");
            }
        }
    }

    /// A sweep whose profile is F3's and whose path is F4's takes no region
    /// of F4; a loft's sections and a key that names a face are read.
    #[test]
    fn paths_sections_and_nested_names_are_told_apart() {
        let sweep = json!({"type": "sweep", "profile": {"sketch": "F3", "region": "r{c1}"},
                           "path": {"sketch": "F4", "curves": ["c1"]}});
        let loft = json!({"type": "loft", "sections": [
            {"type": "profile", "sketch": "F4", "region": "r{c2}"},
            {"type": "face", "body": "F5.b0", "face": "F5:end(r{c1})"}]});
        let bounded = json!({"type": "extrude", "profiles": [
            {"sketch": "F7", "region": "r{b{E{F6:start(r{c2})|F6:side(c2)}},c4}"}]});
        let features = vec![later(5, sweep), later(6, loft), later(8, bounded)];
        let found = uses(features.clone(), FeatureUid(4));
        assert!(keys(&found, 5).is_empty());
        assert_eq!(keys(&found, 6), ["r{c2}"]);
        assert_eq!(keys(&found, 8), ["r{c2}"]);
        let found = uses(features, FeatureUid(3));
        assert_eq!(keys(&found, 5), ["r{c1}"]);
        assert_eq!(keys(&found, 6), ["r{c1}"]);
        assert!(keys(&found, 8).is_empty());
    }
}
