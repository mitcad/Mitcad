// SPDX-License-Identifier: MIT
//! The command line's selection (mitcad#4739): the entities selected in the
//! view before a command and at its selection prompts.
//!
//! - **Noun-verb**: a command started while entities are selected whose
//!   first step asks for a selection takes them at once; any other command
//!   started (not a transparent one) clears the selection, given first to
//!   a command that takes it at a later step (Write Block's objects,
//!   mitcad#5223).
//! - **Verb-noun**: at a selection prompt, clicks and windows in the view
//!   add to the selection (the view's `drafting_select`), and Enter gives
//!   it to the command (the prompt's default). Typed there: `ALL` (every
//!   selectable entity of the space), `P` (previous: what the last command
//!   took), `W` and `C` (a window or a crossing by two corners).
//! - What a command took is the previous selection; the selection is
//!   cleared, but for Grip Edit, after which it stays.
//! - Esc with no command running clears the selection.

use mitcad_geom2d::geometry::P2;

use super::{CommandLine, Modifier, Response};
use crate::command::{Ask, Value};
use crate::handle::Handle;
use crate::select::{self, Selection, WindowKind};
use crate::space::Drafting;

/// For serde: a count of 0 is left out.
pub(super) fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl CommandLine {
    /// The selected entities.
    pub fn selection(&self) -> &Selection {
        &self.selection
    }

    /// The selection to change (the view's clicks and windows).
    pub fn selection_mut(&mut self) -> &mut Selection {
        &mut self.selection
    }

    /// What Enter with nothing typed gives at a selection prompt: the
    /// selection, when there is one (before the step's own default).
    pub(super) fn enter_value(&self, ask: Ask) -> Option<Value> {
        (ask == Ask::Selection && !self.selection.is_empty())
            .then(|| Value::Selection(self.selection.handles().to_vec()))
    }

    /// A selection prompt's default as shown: how many are selected.
    pub(super) fn selection_default(&self, ask: Ask) -> Option<String> {
        (ask == Ask::Selection && !self.selection.is_empty())
            .then(|| self.selection.len().to_string())
    }

    /// Noun-verb: the command just started takes the selection when its
    /// first step asks for one; else the selection is cleared (not for a
    /// transparent command). None when nothing was given.
    pub(super) fn give_selection_at_start(&mut self, drafting: &mut Drafting) -> Option<Response> {
        let (space, transparent) = {
            let run = self.running.as_ref()?;
            (run.space.clone(), run.def.transparent)
        };
        let request = self.request(drafting)?;
        if request.ask != Ask::Selection {
            if !transparent {
                // A command whose first step asks for something else may
                // still take it (Write Block's objects, mitcad#5223).
                self.selection.retain_in(drafting, &space);
                let handles = self.selection.handles().to_vec();
                if !handles.is_empty()
                    && let Some(run) = self.running.as_mut()
                {
                    run.command.given_objects(&handles);
                    run.selection = handles;
                }
                self.selection.clear();
            }
            return None;
        }
        self.selection.retain_in(drafting, &space);
        if self.selection.is_empty() {
            return None;
        }
        let handles = self.selection.handles().to_vec();
        Some(self.give(drafting, Value::Selection(handles)))
    }

    /// A command took a selection: it is the previous one, and the
    /// selection is cleared (Grip Edit's stays).
    pub(super) fn selection_taken(selection: &mut Selection, command: &str, handles: &[Handle]) {
        selection.taken(handles.to_vec());
        if command == "grip_edit" {
            selection.set(handles.iter().copied());
        }
    }

    /// What typed text does at a selection prompt: `ALL`, `P`, `W`, `C`.
    /// None for other text.
    pub(super) fn typed_selection(&mut self, typed: &str, drafting: &Drafting) -> Option<Response> {
        let space = self.running.as_ref()?.space.clone();
        match typed.to_lowercase().as_str() {
            "all" => {
                self.selection.add(select::all(drafting, &space));
            }
            "p" | "previous" => {
                let previous = self.selection.previous().to_vec();
                self.selection.add(previous);
            }
            "w" | "window" => self.modifier = Some(Modifier::Window(WindowKind::Window, None)),
            "c" | "crossing" => self.modifier = Some(Modifier::Window(WindowKind::Crossing, None)),
            _ => return None,
        }
        Some(self.respond(drafting, None, None, None))
    }

    /// A window's or a crossing's second corner given: what it finds is
    /// added to the selection; the selection prompt stays.
    pub(super) fn window_selected(
        &mut self,
        drafting: &Drafting,
        kind: WindowKind,
        first: P2,
        second: P2,
    ) -> Response {
        if let Some(space) = self.running.as_ref().map(|r| r.space.clone()) {
            let found = select::in_window(drafting, &space, first, second, kind);
            self.selection.add(found);
        }
        self.respond(drafting, None, None, None)
    }
}
