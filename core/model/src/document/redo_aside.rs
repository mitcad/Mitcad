// SPDX-License-Identifier: MIT
//! The Redo steps across work that may be taken back as a whole
//! (mitcad#6674): an import stopped half-way, a replay that is not kept.
//!
//! The first step such work makes clears Redo, as every command does, and
//! taking the work back does not bring the steps back: the user who undid a
//! step and then started an import lost it, though the design was as before.
//! The work's own steps, undone one by one while it tries things, may stay
//! on Redo instead. The caller sets Redo aside before the work and offers it
//! again after it; it comes back where the design is what it was. A command
//! made of several steps that takes itself back when it fails runs under
//! [`Document::taken_back_if_failed`], which does both (mitcad#6775).

use super::pose_history::PosesAside;
use super::{Document, Step};
use crate::Kernel;

/// The Redo steps a document had before some work
/// ([`Document::set_redo_aside`]); Redo stays empty unless they are put
/// back.
#[must_use]
pub struct RedoAside {
    steps: Vec<Step>,
    /// The drags that Redo would pose again (mitcad#7378).
    poses: PosesAside,
    /// The revision of the state the steps start from.
    revision: u64,
}

impl<K: Kernel> Document<K> {
    /// Takes the Redo steps away until [`Document::put_redo_back`], before
    /// work that may be taken back as a whole.
    pub fn set_redo_aside(&mut self) -> RedoAside {
        RedoAside {
            steps: std::mem::take(&mut self.redo),
            poses: self.pose_history.take_redo(),
            revision: self.revision,
        }
    }

    /// After that work: Redo is what it was before it when the design is in
    /// the state it was in then (the work was taken back, or changed
    /// nothing), and none of the work's own steps stay on it. When the work
    /// changed the design, the steps set aside start from another state:
    /// they are dropped, as every command drops them.
    pub fn put_redo_back(&mut self, aside: RedoAside) {
        if self.revision == aside.revision {
            self.redo = aside.steps;
            self.pose_history.put_redo_back(aside.poses);
        }
    }

    /// Runs `work`, a command made of several steps (an import), all or
    /// nothing: when it fails, the steps it made are taken back, also when a
    /// cancel of the document's monitor made it fail, and Redo is what it
    /// was before it, with none of the work's own steps on it (mitcad#6775).
    /// `work` merges its steps itself. Such work may run inside other such
    /// work.
    pub fn taken_back_if_failed<T, E>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, E>,
    ) -> Result<T, E> {
        let depth = self.undo_depth();
        let aside = self.set_redo_aside();
        let result = work(self);
        if result.is_err() {
            self.undo_back_to(depth);
        }
        self.put_redo_back(aside);
        result
    }
}

#[cfg(test)]
mod tests {
    use crate::testing::MockKernel;
    use crate::{ComponentUid, Document, Transform};

    fn add(doc: &mut Document<MockKernel>, name: &str) {
        doc.add_component(Some(name), ComponentUid::ROOT, Transform::IDENTITY)
            .expect("the component is added");
    }

    /// A document whose Redo offers one step of the user's, and how many
    /// components it had before that step was undone.
    fn undone() -> (Document<MockKernel>, usize) {
        let mut doc = Document::new(MockKernel::default());
        add(&mut doc, "Mine");
        add(&mut doc, "Undone");
        let components = doc.assembly().components.len();
        doc.undo().expect("a step to undo");
        (doc, components)
    }

    /// Work that is taken back, also step by step onto Redo, and work that
    /// does nothing leave the user's Redo step, which still works.
    #[test]
    fn redo_is_as_before_work_that_is_taken_back() {
        let (mut doc, components) = undone();
        let (label, revision) = (doc.redo_label().map(str::to_owned), doc.redo_revision());
        assert!(revision.is_some());

        let aside = doc.set_redo_aside();
        doc.put_redo_back(aside);
        assert_eq!(doc.redo_revision(), revision);

        let aside = doc.set_redo_aside();
        add(&mut doc, "Tried");
        add(&mut doc, "Tried too");
        doc.undo().expect("the second step");
        doc.undo().expect("the first step");
        doc.put_redo_back(aside);
        assert_eq!(doc.redo_revision(), revision);
        assert_eq!(doc.redo_label().map(str::to_owned), label);

        assert_eq!(doc.redo(), label);
        assert_eq!(doc.assembly().components.len(), components);
        assert_eq!(doc.redo_label(), None);
    }

    /// Work that changed the design drops the steps, as a command does.
    #[test]
    fn redo_is_dropped_after_work_that_stays() {
        let (mut doc, _) = undone();
        let aside = doc.set_redo_aside();
        add(&mut doc, "Kept");
        doc.put_redo_back(aside);
        assert_eq!(doc.redo_label(), None);
        assert_eq!(doc.undo_depth(), 2);
    }

    /// With nothing to redo before it, work taken back step by step leaves
    /// nothing to redo either.
    #[test]
    fn work_taken_back_leaves_no_step_of_its_own() {
        let mut doc = Document::new(MockKernel::default());
        let aside = doc.set_redo_aside();
        add(&mut doc, "Tried");
        doc.undo().expect("the step");
        assert!(doc.redo_label().is_some());
        doc.put_redo_back(aside);
        assert_eq!(doc.redo_label(), None);
    }

    /// Work of several steps that fails leaves the design, Undo and the
    /// user's Redo step, also when it runs inside other such work; work
    /// that succeeds drops the Redo step and stays (mitcad#6775).
    #[test]
    fn failed_work_is_taken_back_and_redo_stays() {
        let (mut doc, components) = undone();
        let before = (doc.revision(), doc.undo_depth(), doc.redo_revision());
        let failed: Result<(), &str> = doc.taken_back_if_failed(|doc| {
            add(doc, "Tried");
            doc.taken_back_if_failed(|doc| {
                add(doc, "Tried too");
                add(doc, "Tried last");
                Err("no")
            })
        });
        assert_eq!(failed, Err("no"));
        assert_eq!(
            (doc.revision(), doc.undo_depth(), doc.redo_revision()),
            before
        );
        assert!(doc.redo().is_some());
        assert_eq!(doc.assembly().components.len(), components);

        doc.undo().expect("the step again");
        let depth = doc.undo_depth();
        let done: Result<(), &str> = doc.taken_back_if_failed(|doc| {
            add(doc, "Kept");
            Ok(())
        });
        assert_eq!(done, Ok(()));
        assert_eq!(doc.undo_depth(), depth + 1);
        assert_eq!(doc.redo_label(), None);
    }
}
