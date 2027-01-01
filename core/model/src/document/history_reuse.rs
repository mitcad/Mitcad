// SPDX-License-Identifier: MIT
//! Undo and redo that keep the results where nothing evaluation reads
//! changes (mitcad#3631): a history step whose state differs from the
//! current one only in names (of components, the root and bodies), the
//! active component, components' colors and empty components made or
//! deleted gives the results the current state has, so the step keeps
//! them instead of going through the timeline again. The commands that
//! make such steps do not recompute either (`Document::rename_component`,
//! `Document::create_component_with`). Any other difference, and an
//! assembly change that a feature's last evaluation read
//! (`Read::Assembly`, the placement of an occurrence the step takes away
//! or brings back, the bodies of such a component), recomputes as before.
//!
//! Parameters that only bindings use (mitcad#5094): a parameter edit, a
//! configuration switch, or their undo and redo, that changes only
//! parameters no feature's last evaluation read (`Read::Param`, nor any
//! other read that follows them, nor a read in a saved Position's
//! evaluation) and the looks the bindings settle from them (a body's or a
//! face's appearance, a body's material, a body's or an occurrence's
//! visibility) evaluates no feature: the results are kept, as for a
//! rename. A suppression binding that changes suppresses or brings back a
//! feature, which is a change of the timeline, and recomputes from it.
//! The undo and redo of a parameter's rename keep the results too, also
//! where a saved Position sets the parameter (mitcad#6737).

use std::collections::BTreeSet;
use std::sync::Arc;

use super::{DocState, Document};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::recompute::{Read, Recomputed, read_holds};

/// Whether evaluating `to` gives `result`, the result of `from`: the two
/// states are the same but for what evaluation does not read (names, the
/// active component, colors, uid counters, the looks bindings settle, the
/// parameters no evaluation in `result` read) and empty components that
/// one of them has and the other not, and no feature's evaluation in
/// `result` read what differs of the assembly.
pub(super) fn evaluates_alike<S>(from: &DocState, to: &DocState, result: &Recomputed<S>) -> bool {
    // The cheap checks first: the timeline and the parameters.
    let same_features = from.features.len() == to.features.len()
        && from
            .features
            .iter()
            .zip(&to.features)
            .all(|(a, b)| Arc::ptr_eq(a, b) || a == b);
    if !same_features || from.marker != to.marker {
        return false;
    }
    let other_values = from.parameters != to.parameters;
    if other_values && !values_unread(from, to, result) {
        return false;
    }
    let Some(only_from) = extra_components(from, to, result) else {
        return false;
    };
    let Some(only_to) = extra_components(to, from, result) else {
        return false;
    };
    // (Components made on one side and others deleted: a structure of its
    // own, evaluated.)
    if !only_from.is_empty() && !only_to.is_empty() {
        return false;
    }
    if !from.assembly.same_but_counters(&to.assembly)
        && !alike_but_shown(&from.assembly, &to.assembly)
        && reads_changed_assembly(from, to, result)
    {
        return false;
    }
    // The drawings by pointer, none of them read (mitcad#4828): a step
    // that changed one takes the evaluation it took before.
    if !crate::drawing::shared::same_drawings(&from.drawings, &to.drawings) {
        return false;
    }
    let mut a = from.clone();
    let mut b = to.clone();
    a.drawings.clear();
    b.drawings.clear();
    without_components(&mut a, &only_from);
    without_components(&mut b, &only_to);
    neutralize(&mut a);
    neutralize(&mut b);
    // The parameters that differ were read by no evaluation (above), and
    // the looks bindings settle are read by none (mitcad#5094). The saved
    // Positions name the parameters as each state does (mitcad#6737).
    if other_values {
        a.parameters = b.parameters.clone();
        a.follow_renames_in_positions(&from.parameters);
    }
    take_bound_looks(&a, &mut b);
    a == b
}

/// Whether an edit that gave `to` changes what a pattern's copies in
/// `result` were worked out from (mitcad#6729): the formula of a parameter
/// that follows one the copies set (a table pattern's rows, parameter
/// steps), or a table such a formula looks values up in. The design's own
/// values can stay with it, so that nothing else tells to recompute.
pub(super) fn copies_follow_edit<S>(to: &DocState, result: &Recomputed<S>) -> bool {
    result
        .results
        .iter()
        .filter_map(|r| r.output.as_ref())
        .flat_map(|output| &output.reads)
        .any(|read| {
            matches!(read, Read::Formula(..) | Read::Table(..)) && !read_holds::<S>(read, to, None)
        })
}

/// Whether every parameter that differs between the states is one that no
/// evaluation of `result` read (mitcad#5094): every read of its features
/// holds in `to` (`recompute::read_holds`: the parameters they read and
/// what follows parameters, such as the print layer height), the values
/// driven dimensions and bound lengths measure are the same, and so are
/// the reads of the saved Positions' evaluations
/// ([`position_reads_hold`]). The document's units are read by every
/// value: a change of them is not alike.
fn values_unread<S>(from: &DocState, to: &DocState, result: &Recomputed<S>) -> bool {
    if from.parameters.context() != to.parameters.context()
        || result.results.len() != to.features.len()
    {
        return false;
    }
    let measured_alike = result
        .measured_params()
        .all(|id| from.parameters.read_bits(id) == to.parameters.read_bits(id));
    if !measured_alike {
        return false;
    }
    let mut positions = BTreeSet::new();
    let reads_hold = result
        .results
        .iter()
        .filter_map(|r| r.output.as_ref())
        .flat_map(|output| &output.reads)
        .all(|read| match read {
            Read::InPosition(id, _) | Read::PositionProblem(id, _) => {
                positions.insert(*id);
                true
            }
            read => read_holds::<S>(read, to, None),
        });
    reads_hold
        && positions
            .into_iter()
            .all(|id| position_reads_hold(from, to, result, id))
}

/// Whether the saved Position `id` evaluates in `to` as it did for
/// `result` (mitcad#5094): its definition with `to`'s values
/// (`position_definition`) can be made and every read of its last
/// evaluation holds there, with what that evaluation measured, or it
/// cannot be made, for the same reason as in `from`. A Position neither
/// state has stays missing.
fn position_reads_hold<S>(from: &DocState, to: &DocState, result: &Recomputed<S>, id: u32) -> bool {
    let Some(position) = to.assembly_positions.iter().find(|p| p.id == id) else {
        return from.assembly_positions.iter().all(|p| p.id != id);
    };
    match super::position_definition(to, position) {
        Ok(mut definition) => result.position_reads.get(&id).is_some_and(|seen| {
            // (The features after a driven dimension read what it measures
            // in the Position, not in the design.)
            definition.take_measured(&seen.measured);
            seen.reads
                .iter()
                .all(|read| read_holds::<S>(read, &definition, None))
        }),
        Err(problem) => {
            !result.position_reads.contains_key(&id)
                && super::position_definition(from, position).err() == Some(problem)
        }
    }
}

/// Whether an edit that takes `from` to `to` changes what a saved Position
/// that a feature of `result` sees geometry in gives (mitcad#6732): a value
/// its evaluation read, or whether it can be made. A Position sets
/// parameters to values of its own, so an expression, a limit or a table
/// can change what follows them there while the design's own values stay
/// and nothing else tells to recompute.
pub(super) fn positions_follow_edit<S>(
    from: &DocState,
    to: &DocState,
    result: &Recomputed<S>,
) -> bool {
    let positions: BTreeSet<u32> = result
        .results
        .iter()
        .filter_map(|r| r.output.as_ref())
        .flat_map(|output| &output.reads)
        .filter_map(|read| match read {
            Read::InPosition(id, _) | Read::PositionProblem(id, _) => Some(*id),
            _ => None,
        })
        .collect();
    positions
        .into_iter()
        .any(|id| !position_reads_hold(from, to, result, id))
}

/// Whether two assemblies differ only in how occurrences are shown (which
/// are, see-through or not) and the folders the browser lists them in,
/// which no evaluation reads (mitcad#5094: a visibility binding;
/// mitcad#7018).
fn alike_but_shown(from: &crate::assembly::Assembly, to: &crate::assembly::Assembly) -> bool {
    if from.occurrences.len() != to.occurrences.len() {
        return false;
    }
    let mut shown = to.clone();
    for (occurrence, before) in shown.occurrences.iter_mut().zip(&from.occurrences) {
        occurrence.visible = before.visible;
        occurrence.transparent = before.transparent;
        occurrence.folder.clone_from(&before.folder);
    }
    shown.same_but_counters(from)
}

/// Gives `to` the looks that bindings settle as `from` has them, which no
/// evaluation reads (mitcad#5094): the appearance, the face appearances,
/// the material and the visibility of each body both have, and the
/// visibility of each occurrence in the same place of both assemblies.
/// The bindings' expressions stay as they are.
fn take_bound_looks(from: &DocState, to: &mut DocState) {
    for (uid, attributes) in &mut to.body_attributes {
        if let Some(before) = from.body_attributes.get(uid) {
            attributes.appearance.clone_from(&before.appearance);
            attributes
                .face_appearances
                .clone_from(&before.face_appearances);
            attributes.material.clone_from(&before.material);
            attributes.visible = before.visible;
        }
    }
    for (occurrence, before) in to
        .assembly
        .occurrences
        .iter_mut()
        .zip(&from.assembly.occurrences)
    {
        if occurrence.uid == before.uid {
            occurrence.visible = before.visible;
        }
    }
}

/// The components `big` has and `small` has not, when each is empty: no
/// feature of the timeline belongs to it, no body is its, and it stands for
/// nothing made elsewhere (a link, a library part, a BUILD part, a
/// feature's component). None when one of them is not.
fn extra_components<S>(
    big: &DocState,
    small: &DocState,
    result: &Recomputed<S>,
) -> Option<BTreeSet<ComponentUid>> {
    let mut extra = BTreeSet::new();
    for component in &big.assembly.components {
        if small.assembly.exists(component.uid) {
            continue;
        }
        let made_elsewhere = component.created_by.is_some()
            || component.link.is_some()
            || component.library.is_some()
            || component.build.is_some();
        let has_features = big.features.iter().any(|f| f.component == component.uid);
        let has_bodies = result.owners.values().any(|owner| *owner == component.uid);
        if made_elsewhere || has_features || has_bodies {
            return None;
        }
        extra.insert(component.uid);
    }
    Some(extra)
}

/// Whether a feature's evaluation in `result` read something of the
/// assembly that differs between the states: its identities
/// (`Read::Assembly`, which also hashes the names), or the placements and
/// bodies of the occurrences and components only one state has.
fn reads_changed_assembly<S>(from: &DocState, to: &DocState, result: &Recomputed<S>) -> bool {
    let occurrences = |state: &DocState| -> BTreeSet<OccurrenceUid> {
        state.assembly.occurrences.iter().map(|o| o.uid).collect()
    };
    let components = |state: &DocState| -> BTreeSet<ComponentUid> {
        state.assembly.components.iter().map(|c| c.uid).collect()
    };
    let gone: BTreeSet<OccurrenceUid> = occurrences(from)
        .symmetric_difference(&occurrences(to))
        .copied()
        .collect();
    let gone_components: BTreeSet<ComponentUid> = components(from)
        .symmetric_difference(&components(to))
        .copied()
        .collect();
    result
        .results
        .iter()
        .filter_map(|r| r.output.as_ref())
        .flat_map(|output| &output.reads)
        .any(|read| match read {
            // A saved explicit cut scope's places (mitcad#4588) are read
            // as the assembly is.
            Read::Assembly(_) | Read::CutScope(..) => true,
            // (Without the names, mitcad#7018.)
            Read::Structure(_) => {
                !crate::features::extrude_scope::same_structure(&from.assembly, &to.assembly)
            }
            Read::Placement(uid, _) | Read::Available(uid, _) => gone.contains(uid),
            Read::Flexed((within, uid), _) => {
                gone.contains(uid) || within.iter().any(|o| gone.contains(o))
            }
            Read::BodyIn(component, ..) | Read::BodiesIn(component, _) => {
                gone_components.contains(component)
            }
            // A saved Position (mitcad#3395) is the whole design with its
            // values: evaluated again.
            Read::InPosition(..) | Read::PositionProblem(..) => true,
            _ => false,
        })
}

/// Takes `components` and their occurrences out of the state's assembly.
fn without_components(state: &mut DocState, components: &BTreeSet<ComponentUid>) {
    if components.is_empty() {
        return;
    }
    let assembly = &mut state.assembly;
    assembly
        .occurrences
        .retain(|o| !components.contains(&o.component));
    assembly.components.retain(|c| !components.contains(&c.uid));
}

/// Clears what evaluation does not read and a rename, an activation, a
/// color, a new component, Transparent or a folder changes: names, the
/// active component, the components' colors, the counters new uids come
/// from, which occurrences are see-through and in which folder
/// (mitcad#7018), the folders of sketches and construction geometry, and the
/// order of the folders.
fn neutralize(state: &mut DocState) {
    state.body_names.clear();
    // The formulas names follow (mitcad#3861).
    state.name_formulas = super::NameFormulas::default();
    state.next_uid = 0;
    // Entries of made and copied components (mitcad#6671).
    state.timeline_entries = Default::default();
    // The folders of sketches and construction geometry (mitcad#7754).
    state.feature_folders.clear();
    // The order of the browser's folders (mitcad#8211).
    state.folder_order.clear();
    // What components that do not build were before (mitcad#7978).
    state.built_parts.clear();
    // Which changes linked components took through others (mitcad#8165).
    state.linked_through.clear();
    let assembly = &mut state.assembly;
    assembly.root_name.clear();
    assembly.active = ComponentUid::ROOT;
    assembly.next_component = 0;
    assembly.next_occurrence = 0;
    for component in &mut assembly.components {
        component.name.clear();
        component.color = None;
        // Whether a linked one's name follows its design's (mitcad#7917).
        if let Some(link) = &mut component.link {
            link.naming = None;
        }
    }
    for occurrence in &mut assembly.occurrences {
        occurrence.transparent = false;
        occurrence.folder = None;
    }
}

impl<K: Kernel> Document<K> {
    /// Keeps the results for a state a history step restored that
    /// evaluates as the one before it ([`evaluates_alike`]): they become
    /// those of its assembly (`Recomputed::take_alike_assembly`); `before`
    /// is the assembly of the state the step replaced.
    pub(super) fn keep_result_for_step(&mut self, before: &crate::assembly::Assembly) {
        self.result
            .take_alike_assembly(before, &self.state.assembly);
        self.note_result_kept();
    }

    /// The results kept for a state that evaluates as the one they were
    /// made for, by a history step or by a command that would have
    /// recomputed (a parameter edit whose parameters no evaluation reads,
    /// mitcad#5094): they say that nothing was evaluated.
    pub(super) fn note_result_kept(&mut self) {
        // Nothing was evaluated or read from the store, as in the
        // recompute the step went without, which found every result in
        // the cache.
        let result = &mut self.result;
        result.evaluated.clear();
        result.times.clear();
        result.restored.clear();
        result.restore_times.clear();
        // As after a recompute (`Document::set_result`).
        self.pin_drawing_subjects();
    }
}

#[cfg(test)]
mod tests {
    //! New Component, a component's rename and their undo and redo keep
    //! the results (no recompute, `Document::recompute_count`), while a
    //! feature that reads the assembly and a geometry change still
    //! recompute (mitcad#3631).

    use serde_json::json;

    use crate::features::SketchPlane;
    use crate::ids::{BodyUid, ComponentUid};
    use crate::test_support::{block, def, extrude, num};
    use crate::testing::MockKernel;
    use crate::transform::Transform;
    use crate::{Document, FeatureStatus};

    /// A design of three components with a block each, and a sketch in
    /// the root: a populated timeline whose results are all there.
    fn populated() -> (Document<MockKernel>, Vec<ComponentUid>) {
        let mut doc = Document::new(MockKernel::default());
        let mut made = Vec::new();
        for (k, name) in ["Base", "Arm", "Lid"].into_iter().enumerate() {
            let at = Transform::translation([100.0 * k as f64, 0.0, 0.0]);
            let (component, _) = doc.create_component(Some(name), at, true).unwrap();
            let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
            let region = doc
                .add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
                .unwrap()
                .region;
            doc.add_feature(&extrude(sketch, &[&region], 20.0, "new_body", &[]), None)
                .unwrap();
            doc.activate_component(ComponentUid::ROOT).unwrap();
            made.push(component);
        }
        doc.add_sketch(SketchPlane::Xy).unwrap();
        doc.recompute();
        (doc, made)
    }

    fn bodies(doc: &Document<MockKernel>) -> Vec<(BodyUid, String)> {
        doc.bodies()
            .into_iter()
            .map(|body| (body.uid, body.name))
            .collect()
    }

    /// Whether the next recompute takes every feature's result from the
    /// last one instead of going through the timeline from the start.
    fn resumes(doc: &Document<MockKernel>) -> bool {
        let state = doc.state();
        doc.last_result().resumes_after(state) == Some(state.features.len())
    }

    #[test]
    fn new_component_at_the_root_and_inside_another_recomputes_nothing() {
        let (mut doc, made) = populated();
        let recomputes = doc.recompute_count();
        let shapes = doc.versions();
        let extrusions = doc.kernel().count("extrude");

        // At the root, activated.
        let (first, placed) = doc
            .create_component(
                Some("Bracket"),
                Transform::translation([0.0, 50.0, 0.0]),
                true,
            )
            .unwrap();
        assert_eq!(doc.recompute_count(), recomputes);
        assert_eq!(doc.assembly().active, first);
        assert_eq!(doc.assembly().name(first), "Bracket");
        let occurrence = doc.assembly().occurrence(placed).unwrap();
        assert_eq!(occurrence.parent, ComponentUid::ROOT);
        assert_eq!(
            doc.placement(placed),
            Some(Transform::translation([0.0, 50.0, 0.0]))
        );
        assert!(resumes(&doc));

        // Inside an existing component, activated there.
        doc.activate_component(made[1]).unwrap();
        let (inner, inside) = doc
            .create_component(None, Transform::translation([5.0, 0.0, 0.0]), true)
            .unwrap();
        assert_eq!(doc.recompute_count(), recomputes);
        assert_eq!(doc.assembly().occurrence(inside).unwrap().parent, made[1]);
        assert_eq!(doc.assembly().active, inner);
        assert_eq!(doc.versions(), shapes);
        assert_eq!(doc.undo_label(), Some("New Component Component1"));
        assert!(resumes(&doc));

        // Undone and redone: names, hierarchy and the active component
        // come back, the results stay.
        assert_eq!(doc.undo().as_deref(), Some("New Component Component1"));
        assert!(!doc.assembly().exists(inner));
        assert_eq!(doc.assembly().active, made[1]);
        assert_eq!(doc.undo().as_deref(), Some("Activate Arm"));
        assert_eq!(doc.assembly().active, first);
        assert_eq!(doc.undo().as_deref(), Some("New Component Bracket"));
        assert!(!doc.assembly().exists(first));
        assert_eq!(doc.assembly().active, ComponentUid::ROOT);
        assert_eq!(doc.placement(placed), None);
        assert_eq!(doc.recompute_count(), recomputes);
        assert!(resumes(&doc));
        assert_eq!(doc.redo().as_deref(), Some("New Component Bracket"));
        assert_eq!(doc.assembly().name(first), "Bracket");
        assert_eq!(doc.assembly().active, first);
        assert_eq!(
            doc.placement(placed),
            Some(Transform::translation([0.0, 50.0, 0.0]))
        );
        assert_eq!(doc.redo().as_deref(), Some("Activate Arm"));
        assert_eq!(doc.redo().as_deref(), Some("New Component Component1"));
        assert_eq!(doc.assembly().occurrence(inside).unwrap().parent, made[1]);
        assert_eq!(doc.recompute_count(), recomputes);
        assert_eq!(doc.versions(), shapes);
        assert_eq!(doc.kernel().count("extrude"), extrusions);
        assert!(doc.stats().error.is_none());
        assert!(resumes(&doc));

        // The next command evaluates its own feature only, after the
        // others' results.
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        assert_eq!(doc.feature(sketch).unwrap().component, inner);
        assert_eq!(doc.recompute_count(), recomputes + 1);
        assert_eq!(doc.stats().evaluated, vec![sketch]);
        assert_eq!(doc.status(sketch), Some(&FeatureStatus::Ok));
    }

    #[test]
    fn undo_and_redo_of_a_rename_recompute_nothing() {
        let (mut doc, made) = populated();
        let before = bodies(&doc);
        let recomputes = doc.recompute_count();
        let shapes = doc.versions();
        // Arm's only body has its default name: it is renamed with it.
        let renamed = doc.rename_component(made[1], "Lever").unwrap();
        let body = renamed.expect("the default-named body follows");
        assert_eq!(doc.body_name(body), "Lever");
        assert_eq!(doc.recompute_count(), recomputes);
        assert!(resumes(&doc));

        assert_eq!(doc.undo().as_deref(), Some("Rename Arm to Lever"));
        assert_eq!(doc.assembly().name(made[1]), "Arm");
        assert_eq!(bodies(&doc), before);
        assert_eq!(doc.recompute_count(), recomputes);
        assert!(resumes(&doc));
        assert_eq!(doc.redo().as_deref(), Some("Rename Arm to Lever"));
        assert_eq!(doc.assembly().name(made[1]), "Lever");
        assert_eq!(doc.body_name(body), "Lever");
        assert_eq!(doc.recompute_count(), recomputes);
        assert_eq!(doc.versions(), shapes);
        // The root's rename too.
        doc.rename_component(ComponentUid::ROOT, "Machine").unwrap();
        doc.undo();
        doc.redo();
        assert_eq!(doc.assembly().name(ComponentUid::ROOT), "Machine");
        assert_eq!(doc.recompute_count(), recomputes);
    }

    #[test]
    fn a_geometry_change_still_recomputes_on_undo_and_redo() {
        let mut b = block();
        b.doc.set_parameter("d3", 35.0).unwrap();
        assert_eq!(b.history(b.body), "prism(F2:0..35)");
        let recomputes = b.doc.recompute_count();
        b.doc.undo();
        assert_eq!(b.doc.recompute_count(), recomputes + 1);
        assert_eq!(b.history(b.body), "prism(F2:0..20)");
        b.doc.redo();
        assert_eq!(b.doc.recompute_count(), recomputes + 2);
        assert_eq!(b.history(b.body), "prism(F2:0..35)");
        // A rename after it keeps them, and undoing both brings the
        // geometry back.
        b.doc
            .rename_component(ComponentUid::ROOT, "Machine")
            .unwrap();
        b.doc.undo();
        assert_eq!(b.doc.recompute_count(), recomputes + 2);
        b.doc.undo();
        assert_eq!(b.doc.recompute_count(), recomputes + 3);
        assert_eq!(b.history(b.body), "prism(F2:0..20)");
    }

    /// An Envelope of its component reads the assembly's structure
    /// (mitcad#1321): New Component and its undo evaluate it again.
    #[test]
    fn a_feature_that_reads_the_assembly_recomputes_with_a_new_component() {
        let mut b = block();
        let envelope = b
            .doc
            .add_feature(&def(json!({"type": "envelope", "detail": 10})), None)
            .unwrap()
            .uid;
        assert_eq!(b.doc.status(envelope), Some(&FeatureStatus::Ok));
        let recomputes = b.doc.recompute_count();
        let (made, _) = b
            .doc
            .create_component(Some("Bracket"), Transform::IDENTITY, false)
            .unwrap();
        assert_eq!(b.doc.recompute_count(), recomputes + 1);
        assert!(b.evaluated().contains(&envelope), "{:?}", b.evaluated());
        assert_eq!(b.doc.status(envelope), Some(&FeatureStatus::Ok));
        b.doc.undo();
        assert!(!b.doc.assembly().exists(made));
        assert_eq!(b.doc.recompute_count(), recomputes + 2);
        // A rename changes nothing it read: the structure tells no names
        // (mitcad#7018).
        b.doc.redo();
        assert_eq!(b.doc.recompute_count(), recomputes + 3);
        b.doc.rename_component(made, "Holder").unwrap();
        b.doc.undo();
        assert_eq!(b.doc.recompute_count(), recomputes + 3);
        assert_eq!(b.doc.assembly().name(made), "Bracket");
    }

    /// An undo past a save keeps the saved occurrence's number from new
    /// ones (mitcad#6877): that number alone is read by no evaluation, so
    /// the next recompute still goes on after the results there are.
    #[test]
    fn a_number_kept_after_an_undo_leaves_the_results_resumable() {
        let (mut doc, made) = populated();
        let at = Transform::translation([0.0, 200.0, 0.0]);
        let saved = doc.add_occurrence(made[0], ComponentUid::ROOT, at).unwrap();
        doc.mark_saved();
        doc.undo();
        assert!(doc.assembly().occurrence(saved).is_none());
        assert_eq!(doc.assembly().next_occurrence, saved.0 + 1);
        assert!(resumes(&doc));
    }

    /// A command that opens copies no definition of the undo steps before
    /// it, and one canceled with nothing changed recomputes nothing; with a
    /// change the design is as it was (mitcad#7018).
    #[test]
    fn a_command_opens_and_cancels_without_going_through_the_design() {
        let mut b = block();
        b.doc.undo();
        b.doc.redo();
        let start = b.doc.command_start();
        assert!(!b.doc.undo.is_empty());
        assert_eq!(start.0.undo.len(), b.doc.undo.len());
        for (held, step) in start.0.undo.iter().zip(&b.doc.undo) {
            assert!(std::sync::Arc::ptr_eq(&held.state, &step.state));
        }
        let (recomputes, revision) = (b.doc.recompute_count(), b.doc.revision());
        b.doc.back_to_start(start).unwrap();
        assert_eq!(b.doc.recompute_count(), recomputes);

        let token = b.doc.begin_command().unwrap();
        b.doc.restore_command(&token).unwrap();
        assert_eq!(b.doc.recompute_count(), recomputes);
        let before = b.history(b.body);
        b.doc.undo();
        b.doc.restore_command(&token).unwrap();
        assert_eq!(b.doc.recompute_count(), recomputes + 2);
        assert_eq!(b.history(b.body), before);
        assert_eq!(b.doc.revision(), revision);
        b.doc.discard_command(&token).unwrap();
    }
}
