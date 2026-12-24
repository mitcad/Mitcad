// SPDX-License-Identifier: MIT
//! The names of faces copied by patterns, mirrors and moves
//! (`<feature>:inst<k>(<face>)`, through copies of copies), and which
//! copies carry a thread feature (mitcad#2537): what the `threads` query
//! and Print Appearance (mitcad#6169) read of them.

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

/// Whether the copies mirror or pattern `copier` makes carry thread
/// feature `thread` (mitcad#2537): it repeats the thread among its
/// features (or a pattern or mirror among them repeats it), or it copies
/// bodies or faces after the thread, which have it. The copy of a face
/// whose feature was repeated without the thread has none. `def` gives a
/// feature's definition, `at` its place on the timeline.
pub fn carries<'a>(
    def: &dyn Fn(FeatureUid) -> Option<&'a FeatureDef>,
    at: &dyn Fn(FeatureUid) -> Option<usize>,
    copier: FeatureUid,
    thread: FeatureUid,
) -> bool {
    let Some(copies) = def(copier) else {
        return false;
    };
    match repeated(copies) {
        Some((PatternObjects::Features { features }, _)) => features
            .iter()
            .any(|feature| *feature == thread || carries(def, at, *feature, thread)),
        Some(_) => at(thread).zip(at(copier)).is_some_and(|(t, c)| t < c),
        None => false,
    }
}
