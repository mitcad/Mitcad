// SPDX-License-Identifier: MIT
//! The selection step of the commands (mitcad#4741 on mitcad#4739's
//! selection): a step asks for entities with [`Ask::Selection`]; the
//! command line gathers them (noun-verb: what was selected before the
//! command; verb-noun: clicks, windows, `ALL`, `P`, `W` and `C` at the
//! prompt, given with Enter) or MCP gives their handles, and the command
//! takes the whole selection as one value and goes on. A step that needs
//! exactly one entity asks for it with [`Ask::Entity`] instead
//! ([`super::pick`]).

use std::collections::HashSet;

use super::{Ask, Request, Value};
use crate::entity::EntityKind;
use crate::handle::Handle;
use crate::select::selectable;
use crate::space::{Drafting, SpaceId};

/// The entities a command's selection step took, each once, in the order
/// they were selected.
#[derive(Clone, Debug, Default)]
pub(super) struct Selecting {
    pub(super) handles: Vec<Handle>,
}

impl Selecting {
    /// The request of the selection step.
    pub(super) fn request(&self, prompt: &str) -> Request {
        Request::new(Ask::Selection, prompt)
    }

    /// Takes the selection given at the step: refused, with nothing taken,
    /// when it is empty, when an entity is not in the space or cannot be
    /// selected (a locked layer's), or when `check` refuses one (why, in
    /// words).
    pub(super) fn take(
        &mut self,
        value: Value,
        drafting: &Drafting,
        space: &SpaceId,
        check: impl Fn(&EntityKind) -> Option<&'static str>,
    ) -> Result<(), String> {
        self.handles = selected(value, drafting, space, check)?;
        Ok(())
    }
}

/// The entities of a selection value, each once: refused as
/// [`Selecting::take`] says.
pub(super) fn selected(
    value: Value,
    drafting: &Drafting,
    space: &SpaceId,
    check: impl Fn(&EntityKind) -> Option<&'static str>,
) -> Result<Vec<Handle>, String> {
    let handles = match value {
        Value::Selection(handles) if !handles.is_empty() => handles,
        Value::Selection(_) | Value::Enter => {
            return Err("Select an entity at least, then press Enter.".to_string());
        }
        _ => return Err("Select the entities in the view, then press Enter.".to_string()),
    };
    let store = drafting
        .space(space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(handles.len());
    for h in handles {
        let Some(e) = store.get(h) else {
            return Err("Something selected is not in this space: select again.".to_string());
        };
        if !selectable(e, &drafting.tables) {
            return Err(
                "Something selected is hidden or on a locked layer: select the others.".to_string(),
            );
        }
        if let Some(why) = check(&e.kind) {
            return Err(format!("{why}: select the others."));
        }
        if seen.insert(h) {
            out.push(h);
        }
    }
    Ok(out)
}
