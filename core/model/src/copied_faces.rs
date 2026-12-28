// SPDX-License-Identifier: MIT
//! The names of faces copied by patterns, mirrors, moves that copy and
//! derives (`<feature>:inst<k>(<face>)`, through copies of copies), and
//! which copies carry a thread feature (mitcad#2537, mitcad#6635): what the
//! `threads` query and Print Appearance (mitcad#6169) read of them; and which
//! faces a thread, a fillet or a chamfer made, by a pattern or mirror that
//! repeated it too.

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

/// The roles of the faces a thread makes of the face it is on
/// (`F5:thread(F4:side(c1))`): a modelled one's crests, flanks and roots
/// (its pieces by either end too), the end chamfers, an undercut and a
/// tapering thread's cone.
const THREAD_ROLES: [&str; 7] = [
    "thread",
    "low_thread",
    "high_thread",
    "thread_chamfer_low",
    "thread_chamfer_high",
    "thread_undercut",
    "thread_taper",
];

/// Whether a thread made the face, by its name: a Thread feature's or a
/// tapped hole's, or one that a pattern or mirror repeated on a copy
/// (`F6:thread(F6:inst1(F4:side(c1)))`, mitcad#6746). Not a copy of such a
/// face, whose name wraps it ([`copied`]).
pub(crate) fn made_by_thread(face: &FaceName) -> bool {
    THREAD_ROLES.contains(&face.role.as_str()) && matches!(face.key, Some(RoleKey::Face(_)))
}

/// Whether a fillet or chamfer made the face, by its name: a Fillet or
/// Chamfer feature's, or one that a pattern or mirror repeated on a copy
/// (`F6:fillet(E{F6:inst1(F4:side0)|F6:inst1(F4:side1)})`, mitcad#6749), the
/// patches at their corners too. Not a copy of such a face, whose name wraps
/// it ([`copied`]).
pub(crate) fn made_by_rounding(face: &FaceName) -> bool {
    match face.role.as_str() {
        "fillet" | "chamfer" => face.key.is_some(),
        "corner" => matches!(face.key, Some(RoleKey::Vertex(_))),
        _ => false,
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

/// As [`copiers`], each copy by the feature that made it and its role
/// (`inst2`, mitcad#6736).
pub fn copies_between(copy: &FaceName, original: &FaceName) -> Option<Vec<(FeatureUid, String)>> {
    let count = copiers(copy, original)?.len();
    let faces = std::iter::successors(Some(copy), |face| copied(face));
    let made = faces.take(count);
    Some(made.map(|face| (face.feature, face.role.clone())).collect())
}

/// What a pattern, a table pattern too, or a mirror copies; None for other
/// features.
pub(crate) fn copied_objects(def: &FeatureDef) -> Option<&PatternObjects> {
    match def {
        FeatureDef::TablePattern(table) => Some(&table.objects),
        _ => repeated(def).map(|(objects, _)| objects),
    }
}

/// Whether the copies feature `copier` makes carry thread feature `thread`
/// (mitcad#2537): a mirror or a pattern, a table pattern too, that repeats
/// the thread among its features (or a pattern or mirror among them repeats
/// it), or one of bodies or faces, a derive (a mirrored component's too) or
/// a move that copies (mitcad#6635) after the thread, whose bodies have it.
/// The copy of a face whose feature was repeated without the thread has
/// none. `def` gives a feature's definition, `at` its place on the timeline.
/// (A table pattern's rows that leave the thread out of their copies:
/// `document/copied_holes.rs`, `carry_thread`.)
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
        copies => match copied_objects(copies) {
            Some(PatternObjects::Features { features }) => features
                .iter()
                .any(|feature| *feature == thread || carries(def, at, *feature, thread)),
            Some(_) => after(),
            None => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_threads_faces_are_known_by_their_names() {
        let made = |name: &str| made_by_thread(&name.parse().unwrap());
        for name in [
            "F5:thread(F4:side(c1))",
            "F5:thread(F4:side(c1))#57",
            "F5:low_thread(F4:side(c1))#0",
            "F6:high_thread(F6:inst1(F4:side(c1)))#0",
            "F6:thread_chamfer_low(F6:inst1(F3:hole0.wall))",
            "F6:thread_chamfer_high(F6:inst1(F3:hole0.wall))",
            "F6:thread_undercut(F4:inst1(F3:hole0.wall))",
            "F6:thread_taper(F6:inst1(F3:hole0.wall))#1",
        ] {
            assert!(made(name), "{name}");
        }
        for name in [
            "F4:side(c1)",
            "F3:hole0.wall",
            "F6:inst1(F4:side(c1))",
            // (A copy: the face it wraps is the thread's.)
            "F7:inst1(F5:thread(F4:side(c1)))",
        ] {
            assert!(!made(name), "{name}");
        }
    }

    #[test]
    fn a_roundings_faces_are_known_by_their_names() {
        let made = |name: &str| made_by_rounding(&name.parse().unwrap());
        for name in [
            "F5:fillet(E{F4:side0|F4:side1})",
            "F6:fillet(E{F6:inst1(F4:side0)|F6:inst1(F4:side1)})#1",
            "F6:chamfer(E{F1:top|F6:inst1(F4:side1)})",
            "F6:corner(V{F4:side0|F4:side1|F4:top})",
        ] {
            assert!(made(name), "{name}");
        }
        for name in [
            "F4:side0",
            "F6:inst1(F5:fillet(E{F4:side0|F4:side1}))",
            "F6:thread(F6:inst1(F4:side(c1)))",
            // (A rib's.)
            "F6:corner(c1)",
        ] {
            assert!(!made(name), "{name}");
        }
    }
}
