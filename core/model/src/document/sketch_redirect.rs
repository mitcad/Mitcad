// SPDX-License-Identifier: MIT
//! Sketch edits redirected to a sketch outside the design's timeline
//! (mitcad#5837; reference/drawing-annotations.md, "The design sketch's
//! commands on a drawing sketch").
//!
//! A drawing sketch keeps the design sketch's own data (entities,
//! constraints and dimensions) under a drawing view. To edit it with the
//! design sketch's `sketch.*` commands, the model api puts it here as a
//! [`SketchDef`] with a copy of the design's parameters that holds one
//! parameter per driving dimension, under a uid no feature has. While the
//! redirect is set, [`Document::edit_sketch`] and
//! [`Document::check_sketch_edit`] of that uid edit this definition with
//! the same [`SketchEdit`] they edit a sketch feature with, and change
//! nothing of the design: no feature, no parameter, no undo step, no
//! recompute and no recorded work step. The caller takes the edited
//! definition back and stores it in its drawing as one undo step.

use super::{Document, ModelError, invalid};
use crate::features::SketchDef;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::parameters::Parameters;
use crate::sketch::edit::{EditReport, SketchEdit};

/// A sketch definition the sketch edits of a command change in place of a
/// sketch feature (see the module).
#[derive(Debug, Clone)]
pub struct SketchRedirect {
    /// The uid the commands name it by; no feature of the design has it.
    pub uid: FeatureUid,
    /// Its name, as the undo step's label and the refusals say it.
    pub name: String,
    pub def: SketchDef,
    /// The design's parameters with the sketch's own dimension parameters:
    /// its edits add and change only these.
    pub params: Parameters,
    /// The label of the last edit made (`Add Line to Sketch1`); None while
    /// nothing was edited.
    pub label: Option<String>,
}

impl SketchRedirect {
    /// Edits the definition as [`Document::edit_sketch`] edits a sketch
    /// feature's; with `check` only tells whether the edit would be taken
    /// and keeps the definition as it was.
    fn edit<T>(
        &mut self,
        what: &str,
        check: bool,
        edit: impl FnOnce(&mut SketchEdit<'_>) -> Result<T, String>,
    ) -> Result<(T, EditReport), ModelError> {
        let mut params = self.params.clone();
        let (value, def, report) = {
            let mut editor = SketchEdit::new(self.def.clone(), &mut params, self.uid, &self.name);
            let value = edit(&mut editor).map_err(invalid)?;
            let (def, report) = editor.finish().map_err(invalid)?;
            (value, def, report)
        };
        if !check {
            self.def = def;
            self.params = params;
            self.label = Some(if what.contains("{sketch}") {
                what.replace("{sketch}", &self.name)
            } else {
                format!("{what} in {}", self.name)
            });
        }
        Ok((value, report))
    }
}

impl<K: Kernel> Document<K> {
    /// Sets the sketch the sketch edits of its uid go to, or (None) ends
    /// the redirect; the redirect set before, with what its edits made.
    pub fn redirect_sketch_edits(
        &mut self,
        redirect: Option<SketchRedirect>,
    ) -> Option<SketchRedirect> {
        std::mem::replace(&mut self.sketch_redirect, redirect.map(Box::new)).map(|r| *r)
    }

    /// The sketch the sketch edits of a uid go to now.
    pub fn sketch_redirect(&self) -> Option<&SketchRedirect> {
        self.sketch_redirect.as_deref()
    }

    /// Whether the sketch edits of `sketch` go to the redirect.
    pub(super) fn is_redirected_sketch(&self, sketch: FeatureUid) -> bool {
        self.sketch_redirect
            .as_ref()
            .is_some_and(|r| r.uid == sketch)
    }

    /// A redirected sketch's edit (see the module); `sketch` is the
    /// redirect's uid ([`Self::is_redirected_sketch`]).
    pub(super) fn redirected_sketch_edit<T>(
        &mut self,
        sketch: FeatureUid,
        what: &str,
        check: bool,
        edit: impl FnOnce(&mut SketchEdit<'_>) -> Result<T, String>,
    ) -> Result<(T, EditReport), ModelError> {
        match self
            .sketch_redirect
            .as_deref_mut()
            .filter(|r| r.uid == sketch)
        {
            Some(redirect) => redirect.edit(what, check, edit),
            None => Err(invalid(format!("feature {sketch} does not exist"))),
        }
    }
}
