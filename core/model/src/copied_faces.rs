// SPDX-License-Identifier: MIT
//! The names of faces copied by patterns, mirrors, moves that copy and
//! derives (`<feature>:inst<k>(<face>)`, through copies of copies), and
//! which copies carry a thread feature (mitcad#2537, mitcad#6635): what the
//! `threads` query and Print Appearance (mitcad#6169) read of them.

use crate::features::pattern::repeated;
use crate::features::{FeatureDef, PatternObjects};
use crate::ids::FeatureUid;
use crate::topo::{FaceName, RoleKey};

/// The face a copy's name wraps (`<feature>:inst<k>(<face>)`); None for a
/// face that is no copy.
pub fn copied(face: &FaceName) -> Option<&FaceName> {
    // (`copy<cell>` for a grid's copy named by its cell, mitcad#2694.)
    let instance = crate::transform::is_copy_role(&face.role);
    match &face.key {
        Some(RoleKey::Face(inner)) if instance => Some(inner),
        _ => None,
    }
}

/// Whether two names name the same face, whatever pieces a split made of
/// it.
pub fn same_face(a: &FaceName, b: &FaceName) -> bool {
    a.feature == b.feature && a.role == b.role && a.key == b.key
}

/// The features whose copies took `original` to `copy`, outermost first:
/// the `inst<k>` wrappers around it in the copy's name, those of patterns
/// of patterns too (a copy of a copy of the face, mitcad#2537); None when
/// `copy` is no copy of it, whatever pieces a split made of either.
pub fn copiers(copy: &FaceName, original: &FaceName) -> Option<Vec<FeatureUid>> {
    let mut by = Vec::new();
    let mut face = copy;
    while let Some(inner) = copied(face) {
        by.push(face.feature);
        if same_face(inner, original) {
            return Some(by);
        }
        face = inner;
    }
    None
}

/// The copies on the way from `original` to `copy`, a copy of it through
/// copies of copies, the outermost first and `copy` itself left out, each
/// with the features whose copies took it to `copy`, outermost first
/// (mitcad#6635). Empty when `copy` is no copy of it, or a copy of the face
/// itself.
pub fn between<'a>(
    copy: &'a FaceName,
    original: &FaceName,
) -> Vec<(&'a FaceName, Vec<FeatureUid>)> {
    let mut found = Vec::new();
    let mut by = Vec::new();
    let mut face = copy;
    while let Some(inner) = copied(face) {
        by.push(face.feature);
        if same_face(inner, original) {
            return found;
        }
        found.push((inner, by.clone()));
        face = inner;
    }
    Vec::new()
}

/// Whether the copies feature `copier` makes carry thread feature `thread`
/// (mitcad#2537): a mirror or a pattern that repeats the thread among its
/// features (or a pattern or mirror among them repeats it), or one of
/// bodies or faces, a derive (a mirrored component's too) or a move that
/// copies (mitcad#6635) after the thread, whose bodies have it. The copy of
/// a face whose feature was repeated without the thread has none. `def`
/// gives a feature's definition, `at` its place on the timeline.
pub fn carries<'a>(
    def: &dyn Fn(FeatureUid) -> Option<&'a FeatureDef>,
    at: &dyn Fn(FeatureUid) -> Option<usize>,
    copier: FeatureUid,
    thread: FeatureUid,
) -> bool {
    let Some(copies) = def(copier) else {
        return false;
    };
    let after = || at(thread).zip(at(copier)).is_some_and(|(t, c)| t < c);
    match copies {
        FeatureDef::Derive(_) => after(),
        FeatureDef::Move(moved) => moved.copy && after(),
        copies => match repeated(copies) {
            Some((PatternObjects::Features { features }, _)) => features
                .iter()
                .any(|feature| *feature == thread || carries(def, at, *feature, thread)),
            Some(_) => after(),
            None => false,
        },
    }
}
