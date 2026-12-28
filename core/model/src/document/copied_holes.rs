// SPDX-License-Identifier: MIT
//! How patterns and mirrors built a copy of a hole (mitcad#6723), read back
//! from their definitions and what they kept of the last recompute, so that
//! a callout on the copy writes the copy's own sizes
//! (`core/model-api/src/hole_callouts.rs`). As a pattern makes its copies
//! (`features/pattern.rs`, `adjust_copies_among`), a copy of the hole is
//! one of these:
//!
//! - built again with the values of the parameters the patterns step for it,
//!   or that its row of a Table Pattern sets (mitcad#6730);
//! - built again at its place with its diameters times the factor of a Size
//!   per Step (or of a `scale` about where the features start on their
//!   faces), its depth and extent its own;
//! - the hole as it is, moved, and scaled whole by any other `scale`.
//!
//! A pattern of bodies copies the hole with its body, which moves or scales
//! it whole besides. The `threads` query reads from the same how long a
//! copy's thread is (`document/threads.rs`, mitcad#6730).

use std::collections::{BTreeMap, BTreeSet};

use mitcad_vec3::{cross, dot, norm, unit};

use super::{DocState, Document};
use crate::copied_faces::{self, copied_objects};
use crate::datum::Vec3;
use crate::features::pattern::{rebuilt_factor, scales_at_contact};
use crate::features::pattern_steps::{set_stepped, stepped_at};
use crate::features::table_pattern::{row_leaves_out, row_parameters};
use crate::features::{FeatureDef, PatternObjects, ThreadData};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::parameters::{ParamId, Parameters};
use crate::topo::{FaceName, REPLACED_ROLE, RoleKey};
use crate::transform::Transform;

/// How a copy of a hole was built ([`Document::copied_hole`]).
#[derive(Debug, Clone)]
pub struct CopiedHole {
    /// The parameters with the values the copy was built with, where
    /// patterns stepped, or a table's row set, some the hole uses for it.
    values: Option<Parameters>,
    /// What the diameters were multiplied by when it was built again.
    factor: f64,
    /// Where it was built again: the hole's motion there.
    built: Transform,
    /// What the finished hole was moved, turned or scaled by after that.
    moved: Transform,
}

/// How far a finished copy's lengths may be from round, relative to them.
const ROUND: f64 = 1e-9;

impl CopiedHole {
    /// The finished hole moved, turned or scaled by `moved`.
    pub(crate) fn moved_whole(moved: Transform) -> Self {
        Self {
            values: None,
            factor: 1.0,
            built: Transform::IDENTITY,
            moved,
        }
    }

    /// The parameters the copy was built with; None: the design's.
    pub fn values(&self) -> Option<&Parameters> {
        self.values.as_ref()
    }

    /// What the hole's diameters (a counterbore's, countersink's or
    /// counterdrill's too) and its thread's size were multiplied by when the
    /// copy was built again, its depths kept.
    pub fn factor(&self) -> f64 {
        self.factor
    }

    /// Whether the copy has the hole's own sizes.
    pub fn is_alike(&self) -> bool {
        self.values.is_none() && self.factor == 1.0 && self.moved.is_orthogonal()
    }

    /// What the finished hole's lengths across and along its axis were
    /// multiplied by after it was built (1 and 1 for a hole only moved).
    /// `axis` gives the direction of the original hole's axis, asked only
    /// where the scale is not the same in every direction. None where that
    /// is not known, or where the scale leaves the hole not round.
    pub fn stretch(&self, axis: impl FnOnce() -> Option<Vec3>) -> Option<(f64, f64)> {
        let moved = &self.moved;
        if moved.is_orthogonal() {
            return Some((1.0, 1.0));
        }
        let determinant = moved.determinant().abs();
        if !determinant.is_finite() || determinant <= 0.0 {
            return None;
        }
        let factor = determinant.cbrt();
        if Transform::scale([0.0; 3], [1.0 / factor; 3])
            .after(moved)
            .is_orthogonal()
        {
            return Some((factor, factor));
        }
        let axis = unit(self.built.apply_vector(axis()?))?;
        // Two directions across the axis, and where the three go.
        let least = (0..3).min_by(|a, b| axis[*a].abs().total_cmp(&axis[*b].abs()))?;
        let x = unit(cross(
            axis,
            std::array::from_fn(|i| f64::from(u8::from(i == least))),
        ))?;
        let [a, u, v] = [axis, x, cross(axis, x)].map(|d| moved.apply_vector(d));
        let (along, across) = (norm(a), norm(u));
        let square = |p: Vec3, q: Vec3| dot(p, q).abs() <= ROUND * norm(p) * norm(q);
        let round = square(a, u)
            && square(a, v)
            && square(u, v)
            && (norm(v) - across).abs() <= ROUND * across;
        round.then_some((across, along))
    }
}

/// Whether pattern or mirror `def` copies features (not bodies or faces).
fn copies_features(def: &FeatureDef) -> bool {
    matches!(copied_objects(def), Some(PatternObjects::Features { .. }))
}

/// Whether the copies that `copies` name (as [`Document::copied_hole`]'s)
/// carry thread feature `thread`: each pattern or mirror repeats it or
/// copies what has it ([`copied_faces::carries`]), and no row of a table
/// pattern among them leaves it out of its copy (mitcad#6736).
pub(super) fn carry_thread(
    state: &DocState,
    copies: &[(FeatureUid, String)],
    thread: FeatureUid,
) -> bool {
    let def = |uid: FeatureUid| state.entry(uid).map(|entry| &entry.def);
    copies.iter().all(|(copier, role)| {
        copied_faces::carries(&def, &|uid| state.position(uid), *copier, thread)
            && !left_out_by_row(state, *copier, role, thread)
    })
}

/// Whether the copies that `copies` name (as [`Document::copied_hole`]'s)
/// of a face carry the thread that pattern or mirror `by` put on it by its
/// place (mitcad#6742): each copies bodies or faces after `by`, which have
/// it, as a derive and a move that copies do (mitcad#6635). A pattern of
/// features copies the face without it (one that repeats `by` keeps the
/// faces it puts the thread on itself).
pub(super) fn carry_placed(
    state: &DocState,
    copies: &[(FeatureUid, String)],
    by: FeatureUid,
) -> bool {
    copies.iter().all(|(copier, _)| {
        state.entry(*copier).is_some_and(|entry| match &entry.def {
            FeatureDef::Derive(_) => true,
            FeatureDef::Move(moved) => moved.copy,
            def => copied_objects(def)
                .is_some_and(|objects| !matches!(objects, PatternObjects::Features { .. })),
        }) && state
            .position(by)
            .zip(state.position(*copier))
            .is_some_and(|(put, copied)| put < copied)
    })
}

/// Whether `copier` is a table pattern whose row for the copy `role` leaves
/// feature `uid` out, by the feature's suppression condition.
fn left_out_by_row(state: &DocState, copier: FeatureUid, role: &str, uid: FeatureUid) -> bool {
    let Some(FeatureDef::TablePattern(pattern)) = state.entry(copier).map(|entry| &entry.def)
    else {
        return false;
    };
    let element = role
        .strip_prefix("inst")
        .and_then(|k| k.parse::<usize>().ok());
    let (Some(condition), Some(table), Some(element)) = (
        state.bindings.suppressed_when.get(&uid),
        state.tables.get(&pattern.table),
        element,
    ) else {
        return false;
    };
    row_leaves_out(
        pattern,
        copier,
        table,
        &state.parameters,
        element,
        condition,
    )
}

impl<K: Kernel> Document<K> {
    /// How the copy of hole feature `hole` was built that `copies` name,
    /// outermost first, each by the pattern or mirror that made it and its
    /// role (`F7:inst1(F5:inst2(F4:hole0.wall))`: F7's `inst1`, F5's
    /// `inst2`). None of them: the hole itself.
    pub fn copied_hole(&self, hole: FeatureUid, copies: &[(FeatureUid, String)]) -> CopiedHole {
        let mut built = Transform::IDENTITY;
        let mut moved = Transform::IDENTITY;
        // Whether every scale of the tool is about where it meets its face,
        // and whether a copier copied the hole with its body.
        let mut contact = true;
        let mut with_body = false;
        // The steps of the copiers inside the last one, added up, and the
        // last one's, which it sets first.
        let mut inner: BTreeMap<ParamId, f64> = BTreeMap::new();
        let mut outer: BTreeMap<ParamId, f64> = BTreeMap::new();
        // The values a table pattern's row built the copy with. No pattern
        // or mirror repeats a table pattern, so it is the last of them.
        let mut row: Option<(Parameters, BTreeSet<ParamId>)> = None;
        let params = self.parameters();
        for (copier, role) in copies.iter().rev() {
            let def = self.feature(*copier).map(|entry| &entry.def);
            let element = self.copy_element(*copier, role);
            let step = element.map_or(Transform::IDENTITY, |(_, transform, _)| *transform);
            if with_body || !def.is_some_and(copies_features) {
                with_body = true;
                moved = step.after(&moved);
                continue;
            }
            built = step.after(&built);
            contact &= step.is_rigid() || def.is_some_and(scales_at_contact);
            for (id, by) in std::mem::take(&mut outer) {
                *inner.entry(id).or_insert(0.0) += by;
            }
            if let (Some(def), Some((index, _, Some(record)))) = (def, element) {
                outer = stepped_at(def, record, index, &|id| params.value(id));
            }
            if let (Some(FeatureDef::TablePattern(pattern)), Some((index, _, _))) = (def, element) {
                row = self
                    .table(&pattern.table)
                    .and_then(|table| row_parameters(pattern, *copier, table, params, index));
            }
        }
        inner.retain(|_, by| *by != 0.0);

        let mut copy = CopiedHole {
            values: None,
            factor: 1.0,
            built,
            moved,
        };
        // The finished hole moved to its place instead of built there.
        let finished = |copy: &mut CopiedHole| {
            copy.moved = copy.moved.after(&copy.built);
            copy.built = Transform::IDENTITY;
        };
        if row.is_some() || !inner.is_empty() || !outer.is_empty() {
            // Built again with its values only where it is not scaled or
            // mirrored, and not one with a cut scope
            // (`HoleDef::placed_tool`).
            let scoped = matches!(
                self.feature(hole).map(|entry| &entry.def),
                Some(FeatureDef::Hole(def)) if def.cut_scope.is_some()
            );
            if built.is_rigid() && !scoped {
                // The inner patterns' steps on what the last one set.
                let design = (row.is_none() && outer.is_empty()).then_some(params);
                let (mut values, mut changed) =
                    row.unwrap_or_else(|| (params.clone(), BTreeSet::new()));
                let set = set_stepped(&mut values, Some(params), &outer).and_then(|by_outer| {
                    changed.extend(by_outer);
                    changed.extend(set_stepped(&mut values, design, &inner)?);
                    Ok(())
                });
                // (Values the hole does not use leave it as it is.)
                let used = self
                    .feature(hole)
                    .is_some_and(|entry| entry.def.params().iter().any(|id| changed.contains(id)));
                copy.values = (set.is_ok() && used).then_some(values);
            } else {
                finished(&mut copy);
            }
        } else if !built.is_orthogonal() {
            match rebuilt_factor(&built).filter(|_| contact) {
                Some(factor) => copy.factor = factor,
                None => finished(&mut copy),
            }
        }
        copy
    }

    /// The finished thing that `copies` name (as [`Document::copied_hole`]'s)
    /// copied as it was, whatever the patterns copy: what it was moved,
    /// turned or scaled by (mitcad#6736, the cone of a thread copied whole).
    pub(crate) fn copied_whole(&self, copies: &[(FeatureUid, String)]) -> CopiedHole {
        let moved = copies
            .iter()
            .rev()
            .filter_map(|(copier, role)| self.copy_element(*copier, role))
            .fold(Transform::IDENTITY, |moved, (_, step, _)| {
                step.after(&moved)
            });
        CopiedHole::moved_whole(moved)
    }

    /// How the copy of a thread feature's face `face` that `copies` name (as
    /// [`Document::copied_hole`]'s) was built, and its thread with it: a
    /// pattern or mirror of the feature threads the copies at the size they
    /// take (mitcad#6741). The wall of a hole is built again, its thread's
    /// length and offset its own, where the hole is; any other face, and
    /// one copied with its body, was moved or scaled whole.
    pub(crate) fn copied_thread(
        &self,
        face: &FaceName,
        copies: &[(FeatureUid, String)],
    ) -> CopiedHole {
        let mut made = face;
        while let Some(inner) = copied_faces::copied(made) {
            made = inner;
        }
        match self.feature(made.feature).map(|entry| &entry.def) {
            Some(FeatureDef::Hole(_)) => self.copied_hole(made.feature, copies),
            _ => self.copied_whole(copies),
        }
    }

    /// The Hole feature of this design that made the face `face`, and which
    /// of its holes, also through the names of the faces made from it (a
    /// pattern's copy, a thread's groove, mitcad#7221). None for a face of a
    /// derived part or a replaced component: its name inside is one of
    /// another design, whose numbers mean nothing here.
    pub fn hole_of_face(&self, face: &FaceName) -> Option<(FeatureUid, usize)> {
        let (hole, index) = hole_in_name(face, true)?;
        matches!(
            self.feature(hole).map(|entry| &entry.def),
            Some(FeatureDef::Hole(_))
        )
        .then_some((hole, index))
    }

    /// The thread that CAM took the wall `face` to have before mitcad#7221,
    /// in the words it had: that of the Hole feature whose number the face's
    /// name ends in, whichever design the name is of, at the original's size
    /// on every copy. Only to tell what a Hole Selection of a design saved
    /// then found; the thread itself is never read so. With it how deep it
    /// went from the top of the hole; None for all of it.
    pub fn thread_told_before(&self, face: &FaceName) -> Option<(String, Option<f64>)> {
        let (hole, _) = hole_in_name(face, false)?;
        let FeatureDef::Hole(def) = &self.feature(hole)?.def else {
            return None;
        };
        let thread = def.thread.as_ref()?;
        let value = |id| self.parameters().value(id);
        let data = match &thread.custom {
            Some(own) => {
                ThreadData::custom_on(own.basis, value(own.major)?, value(own.pitch)?, "").ok()?
            }
            None => thread.size().data().ok()?,
        };
        let class = thread.class.as_deref().unwrap_or_default();
        let words = thread_words(&data.designation, class, 1, thread.right_handed);
        let deep = |length| thread.offset.and_then(value).unwrap_or(0.0) + length;
        Some((words, thread.length.and_then(value).map(deep)))
    }
}

/// A thread in the words CAM names and compares it by: `M6x1`, then the
/// class (` - 6H`), its starts when more than one and ` LH` when so
/// (mitcad#7221).
pub fn thread_words(designation: &str, class: &str, starts: u32, right_handed: bool) -> String {
    let mut words = designation.to_owned();
    if !class.trim().is_empty() {
        words.push_str(&format!(" - {}", class.trim()));
    }
    // (A multi-start trapezoidal designation says its starts.)
    if starts > 1 && !words.contains('(') {
        words.push_str(&format!(" {starts}-start"));
    }
    if !right_handed {
        words.push_str(" LH");
    }
    words
}

/// The feature and the number of the hole a face's name names, also inside
/// the names of faces made from it; with `here`, not inside a name that
/// another design gave.
fn hole_in_name(face: &FaceName, here: bool) -> Option<(FeatureUid, usize)> {
    let index = face
        .role
        .strip_prefix("hole")
        .and_then(|rest| rest.split_once('.'))
        .and_then(|(digits, _)| digits.parse::<usize>().ok());
    if let Some(index) = index {
        return Some((face.feature, index));
    }
    match &face.key {
        Some(RoleKey::Face(_)) if here && (face.role == PART || face.role == REPLACED_ROLE) => None,
        Some(RoleKey::Face(inner)) => hole_in_name(inner, here),
        _ => None,
    }
}

/// The role of a derived part's face, named after a face of its own design
/// (`F12:part(F5:hole0.wall)`).
const PART: &str = "part";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_holes_number_is_read_only_in_names_of_this_design() {
        let hole = |name: &str, here| hole_in_name(&name.parse().unwrap(), here);
        let own = Some((FeatureUid(5), 2));
        for name in [
            "F5:hole2.wall",
            "F5:hole2.cbore_wall",
            "F7:inst1(F5:hole2.wall)#1",
            "F7:inst1(F5:thread(F5:hole2.wall)#3)",
        ] {
            assert_eq!((hole(name, true), hole(name, false)), (own, own), "{name}");
        }
        // Of a part's own design, also on a copy of the part.
        for name in [
            "F12:part(F5:hole2.wall)",
            "F14:inst1(F12:part(F5:hole2.wall))",
            "F9:replaced(F5:hole2.wall)",
        ] {
            assert_eq!((hole(name, true), hole(name, false)), (None, own), "{name}");
        }
        assert_eq!(hole("F3:import(5)", false), None);
    }

    #[test]
    fn a_threads_words_say_its_class_starts_and_hand() {
        assert_eq!(thread_words("M6x1", " 6H ", 1, true), "M6x1 - 6H");
        assert_eq!(thread_words("M6x1", "", 1, false), "M6x1 LH");
        assert_eq!(thread_words("10x4", "7e", 2, false), "10x4 - 7e 2-start LH");
        assert_eq!(thread_words("Tr40x14(P7)", "", 2, true), "Tr40x14(P7)");
    }
}
