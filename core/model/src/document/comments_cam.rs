// SPDX-License-Identifier: MIT
//! Comments on the CAM (mitcad#7223): a setup, an operation or a toolpath
//! pattern as a comment's target ([`CommentTarget`]'s `cam_setup`,
//! `cam_operation` and `cam_pattern`), and the name it has.
//!
//! Setups and operations are named by their ids, which are never given
//! again, so a comment stays with its own through renames and moves, and a
//! copy of an operation has none. A pattern has no id: it is named by one
//! of its operations, and when that one leaves it, the comment goes on by
//! another ([`DocState::comments_follow_patterns`]). The name a target had
//! last is kept with the comment (`Comment::last_name`), so that one whose
//! operation is deleted still says which it was.

use super::DocState;
use super::comments::CommentTarget;
use crate::cam::{CamPattern, CamState};

impl CommentTarget {
    /// Whether it is a setup, an operation or a toolpath pattern, by its
    /// fields.
    pub fn is_cam(&self) -> bool {
        self.cam_setup.is_some() || self.cam_operation.is_some() || self.cam_pattern.is_some()
    }
}

/// The pattern an operation is in, in any setup.
fn pattern_of(cam: &CamState, operation: u32) -> Option<&CamPattern> {
    cam.setups
        .iter()
        .find_map(|s| s.pattern_of(operation).map(|p| &s.patterns[p]))
}

/// The name the CAM target has now; none when it is deleted, or for
/// another target.
pub fn cam_target_name<'a>(cam: &'a CamState, target: &CommentTarget) -> Option<&'a str> {
    if let Some(id) = target.cam_setup {
        let setup = cam.setups.iter().find(|s| s.id == id)?;
        return Some(&setup.name);
    }
    if let Some(id) = target.cam_operation {
        let (setup, operation) = cam.find_operation(id)?;
        return Some(&cam.setups[setup].operations[operation].name);
    }
    pattern_of(cam, target.cam_pattern?).map(|p| p.name.as_str())
}

/// The operation that names, in `new`, the pattern `id` named in `old`: of
/// the patterns there now, the one with the most of its operations (the one
/// `id` is in before another with as many), by `id` or else by the first of
/// them it has. `id` itself when it named none or all of them are gone.
fn renamed_pattern(old: &CamState, new: &CamState, id: u32) -> u32 {
    let Some(before) = pattern_of(old, id) else {
        return id;
    };
    let mut best: Option<((usize, bool), &CamPattern)> = None;
    for pattern in new.setups.iter().flat_map(|s| &s.patterns) {
        let has = |operation: &&u32| pattern.operations.contains(operation);
        let shared = before.operations.iter().filter(has).count();
        let rank = (shared, pattern.operations.contains(&id));
        if shared > 0 && best.is_none_or(|(most, _)| rank > most) {
            best = Some((rank, pattern));
        }
    }
    let Some((_, pattern)) = best else {
        return id;
    };
    if pattern.operations.contains(&id) {
        return id;
    }
    let mut kept = before.operations.iter().copied();
    kept.find(|o| pattern.operations.contains(o)).unwrap_or(id)
}

impl DocState {
    /// The comments on toolpath patterns go on by an operation the pattern
    /// still has, when the CAM changes to `new` (called in the edit that
    /// changes it, one undo step).
    pub fn comments_follow_patterns(&mut self, new: &CamState) {
        for comment in &mut self.comments {
            if let Some(id) = &mut comment.target.cam_pattern {
                *id = renamed_pattern(&self.cam, new, *id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// A setup with the operations 2 to 6 and these patterns.
    fn cam(patterns: &[(&str, &[u32])]) -> CamState {
        let mut state = CamState::default();
        let operations: Vec<_> = (2..=6)
            .map(|id| json!({"id": id, "name": format!("Op {id}"), "kind": {"type": "pocket"}, "tool": 1}))
            .collect();
        let patterns: Vec<_> = patterns
            .iter()
            .map(|(name, operations)| json!({"name": name, "operations": operations}))
            .collect();
        let setup =
            json!({"id": 1, "name": "Setup 1", "operations": operations, "patterns": patterns});
        state.setups.push(serde_json::from_value(setup).unwrap());
        state
    }

    fn target(value: serde_json::Value) -> CommentTarget {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn a_target_has_the_name_of_what_it_names() {
        let cam = cam(&[("Plates", &[3, 4])]);
        let name = |value| cam_target_name(&cam, &target(value));
        assert_eq!(name(json!({"cam_setup": 1})), Some("Setup 1"));
        assert_eq!(name(json!({"cam_operation": 3})), Some("Op 3"));
        assert_eq!(name(json!({"cam_pattern": 4})), Some("Plates"));
        for gone in [
            json!({"cam_setup": 2}),
            json!({"cam_operation": 1}),
            json!({"cam_pattern": 2}),
            json!({"feature": "F1"}),
        ] {
            assert_eq!(name(gone.clone()), None, "{gone}");
        }
    }

    #[test]
    fn a_pattern_is_followed_by_an_operation_it_still_has() {
        let old = cam(&[("A", &[2, 3, 4]), ("B", &[5, 6])]);
        let same = cam(&[("Renamed", &[2, 3, 4]), ("B", &[5, 6])]);
        assert_eq!(renamed_pattern(&old, &same, 3), 3);
        // The operation left it: by another of the pattern's.
        let left = cam(&[("A", &[3, 4]), ("B", &[5, 6])]);
        assert_eq!(renamed_pattern(&old, &left, 2), 3);
        assert_eq!(renamed_pattern(&old, &left, 4), 4);
        // Gone into another pattern: the comment stays with the old one's.
        let moved = cam(&[("A", &[3, 4]), ("B", &[2, 5, 6])]);
        assert_eq!(renamed_pattern(&old, &moved, 2), 3);
        // The pattern deleted: nothing names it, and no other takes it.
        let deleted = cam(&[("B", &[5, 6])]);
        assert_eq!(renamed_pattern(&old, &deleted, 2), 2);
        assert_eq!(pattern_of(&deleted, 2).map(|p| p.name.as_str()), None);
    }
}
