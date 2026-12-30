// SPDX-License-Identifier: MIT
//! Items whose operation changed nothing in the file, named by a later
//! mirror as its object (mitcad#2711).
//!
//! An extrusion whose tool lies wholly in material an earlier cut of the
//! same sketch removed (its regions among that cut's, up to the same end)
//! changes nothing in the file: the replay skips it as failed in the file
//! (`FAILED_IN_FILE`), with a placeholder. The file still built its tool,
//! and a mirror of it reflects that tool and cuts the body with it: in a
//! reported design 388.3 mm³ on the other side of the mirror plane. The
//! earlier cut's tool holds that tool, so the mirror's object is the
//! earlier cut, its tool mirrored as it is (Identical): rebuilt at the
//! mirrored place (Adjust) up to the same end face, the earlier cut's
//! image ran through the body between them (1867.6 mm³).
//!
//! What the replay keeps for it: the extrusion definition each extrusion
//! feature came in with, the definitions of the item being tried, and for
//! each item that failed in the file the feature whose tool holds its tool.

use std::collections::HashMap;

use mitcad_model::FeatureUid;
use serde_json::Value;

/// See the module comment.
#[derive(Debug, Clone, Default)]
pub struct Unchanged {
    /// The extrusion definition each extrusion feature came in with (or was
    /// edited to for a later pattern or mirror), with its item's timeline
    /// index.
    pub tools: HashMap<FeatureUid, (i64, Value)>,
    /// The extrusion definitions of the item last tried, by its timeline
    /// index.
    pub tried: Option<(i64, Vec<Value>)>,
    /// Items that failed in the file, by timeline index: the feature whose
    /// tool holds theirs.
    pub held_by: HashMap<i64, FeatureUid>,
}

impl Unchanged {
    /// Keeps the extrusion definition `def` of `uid`, the feature of the
    /// item at `index`; other definitions are not kept.
    pub fn keep_tool(&mut self, uid: FeatureUid, index: i64, def: &Value) {
        if def["type"] == "extrude" {
            self.tools.insert(uid, (index, def.clone()));
        }
    }

    /// The extrusion `uid` was edited to `def`.
    pub fn edited(&mut self, uid: FeatureUid, def: &Value) {
        if let Some(index) = self.tools.get(&uid).map(|t| t.0) {
            self.keep_tool(uid, index, def);
        }
    }

    /// Keeps the extrusion definitions among `defs` (each candidate's
    /// last) as the item's at `index`, with those of its earlier tries.
    pub fn keep_tried<'a>(&mut self, index: i64, defs: impl Iterator<Item = &'a Value>) {
        if self.tried.as_ref().is_none_or(|(i, _)| *i != index) {
            self.tried = Some((index, Vec::new()));
        }
        if let Some((_, kept)) = &mut self.tried {
            for def in defs.filter(|d| d["type"] == "extrude") {
                if !kept.contains(def) {
                    kept.push(def.clone());
                }
            }
        }
    }

    /// The item at `index` failed in the file: the latest extrusion before
    /// it whose tool holds the tool of one of its definitions tried, kept
    /// for a later mirror of it. Returns that feature.
    pub fn failed(&mut self, index: i64) -> Option<FeatureUid> {
        let tried = match &self.tried {
            Some((i, defs)) if *i == index => defs,
            _ => return None,
        };
        let uid = holder(&self.tools, index, tried)?;
        self.held_by.insert(index, uid);
        Some(uid)
    }
}

/// The feature of `tools` made before the item at `before` (the latest)
/// whose tool holds the tool of one of `tried`.
pub fn holder(
    tools: &HashMap<FeatureUid, (i64, Value)>,
    before: i64,
    tried: &[Value],
) -> Option<FeatureUid> {
    tools
        .iter()
        .filter(|(_, (index, def))| *index < before && tried.iter().any(|t| holds(def, t)))
        .max_by_key(|(_, (index, _))| *index)
        .map(|(uid, _)| *uid)
}

/// Whether the tool of the extrusion `outer` holds that of `inner`: both
/// cut or both join, equal but for their profiles and participants, each
/// profile of `inner` one of `outer`'s (the same regions of the same
/// sketch, extruded alike).
pub fn holds(outer: &Value, inner: &Value) -> bool {
    let rest = |d: &Value| {
        let mut d = d.clone();
        if let Some(m) = d.as_object_mut() {
            m.remove("profiles");
            m.remove("participants");
        }
        d
    };
    let profiles = |d: &Value| d.get("profiles").and_then(Value::as_array).cloned();
    outer["type"] == "extrude"
        && matches!(outer["operation"].as_str(), Some("cut" | "join"))
        && rest(outer) == rest(inner)
        && match (profiles(outer), profiles(inner)) {
            (Some(outer), Some(inner)) => {
                !inner.is_empty() && inner.iter().all(|p| outer.contains(p))
            }
            _ => false,
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A cut of `regions` of one sketch up to a face.
    fn cut(regions: &[&str]) -> Value {
        let profiles: Vec<Value> = regions
            .iter()
            .map(|r| json!({"sketch": "F2", "region": r}))
            .collect();
        json!({"type": "extrude", "operation": "cut", "flip": false, "profiles": profiles,
               "extent": {"type": "to_object",
                          "object": {"type": "face", "body": "F1.b0", "face": "F1:end(r1)"}}})
    }

    #[test]
    fn a_cut_of_some_of_an_earlier_cut_s_regions_alike_is_held_by_it() {
        let both = cut(&["r{c1}", "r{c2}"]);
        assert!(holds(&both, &cut(&["r{c2}"])));
        assert!(holds(&both, &cut(&["r{c2}", "r{c1}"])));
        // Participants do not matter.
        let mut limited = cut(&["r{c1}"]);
        limited["participants"] = json!(["F1.b0"]);
        assert!(holds(&both, &limited));
        // Another region, another end, the other way or another operation
        // are not held.
        assert!(!holds(&both, &cut(&["r{c3}"])));
        assert!(!holds(&both, &cut(&[])));
        let mut through = cut(&["r{c2}"]);
        through["extent"] = json!({"type": "through_all"});
        assert!(!holds(&both, &through));
        let mut flipped = cut(&["r{c2}"]);
        flipped["flip"] = json!(true);
        assert!(!holds(&both, &flipped));
        let mut join = cut(&["r{c2}"]);
        join["operation"] = json!("join");
        assert!(!holds(&both, &join));
        // An intersection's tool holding another's says nothing.
        let mut common = both.clone();
        common["operation"] = json!("intersect");
        let mut inner = cut(&["r{c2}"]);
        inner["operation"] = json!("intersect");
        assert!(!holds(&common, &inner));
    }

    #[test]
    fn an_item_that_failed_in_the_file_is_held_by_the_latest_extrusion_before_it() {
        let (first, second, later): (FeatureUid, FeatureUid, FeatureUid) = (
            "F3".parse().unwrap(),
            "F5".parse().unwrap(),
            "F9".parse().unwrap(),
        );
        let mut unchanged = Unchanged::default();
        unchanged.keep_tool(first, 2, &cut(&["r{c1}", "r{c2}"]));
        unchanged.keep_tool(second, 4, &cut(&["r{c2}"]));
        // After the item: not its holder.
        unchanged.keep_tool(later, 9, &cut(&["r{c2}"]));
        // Not an extrusion: not kept.
        unchanged.keep_tool(
            "F4".parse().unwrap(),
            3,
            &json!({"type": "fillet", "profiles": []}),
        );
        assert_eq!(unchanged.tools.len(), 3);
        // The item's definitions over two tries, with one that is not an
        // extrusion.
        unchanged.keep_tried(6, [cut(&["r{c3}"])].iter());
        unchanged.keep_tried(6, [cut(&["r{c2}"]), json!({"type": "fillet"})].iter());
        assert_eq!(unchanged.tried.as_ref().map(|t| t.1.len()), Some(2));
        assert_eq!(unchanged.failed(6), Some(second));
        assert_eq!(unchanged.held_by.get(&6), Some(&second));
        // Another item's definitions are not the failed item's.
        assert_eq!(unchanged.failed(7), None);
        // An edited extrusion is held by what it is now.
        unchanged.edited(second, &cut(&["r{c1}"]));
        unchanged.keep_tried(8, [cut(&["r{c2}"])].iter());
        assert_eq!(unchanged.failed(8), Some(first));
        // None holds a region of its own.
        unchanged.keep_tried(10, [cut(&["r{c7}"])].iter());
        assert_eq!(unchanged.failed(10), None);
        assert!(!unchanged.held_by.contains_key(&10));
    }
}
