// SPDX-License-Identifier: MIT
//! Live previews (mitcad#5542): what the running command's next step would
//! do with the pointer, before the click. The step is given the pointer as
//! its value on a copy of the drawing: the command started again on a
//! copy of the drawing it started on and given what it took, as Back does
//! ([`super::feed`]), then the pointer's value; or, for a command whose
//! steps are slow to give again, its own quick form of the step
//! ([`Command::preview`](super::Command::preview)) on a copy of the
//! drawing as it is. Nothing of the design changes.
//!
//! A step that draws nothing until the steps after it are answered
//! (Insert's scale and rotation, a text's height, rotation and text) is
//! followed by those steps answered as Enter answers them, a text step
//! without a default by a placeholder ([`follow_defaults`]), so that a
//! block reference or a text is previewed where it would go.
//!
//! A copy shares the stores' chunks until they are edited, and only the
//! chunks the copy does not share with the drawing are compared with it
//! ([`changes`]): a preview costs the step's own work, never a walk of
//! every entity.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::{CommandLine, SnapOverride, feed};
use crate::command::{Ask, Command, Context, Request, Step, Value};
use crate::entity::Entity;
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::store::{ChunkToken, Store, StoreItem};

/// What the running command's next step would do with the pointer.
#[derive(Clone, Debug, Default)]
pub struct Preview {
    /// The running command's id; None when none runs in the space.
    pub command: Option<&'static str>,
    /// What its step asks.
    pub ask: Option<Ask>,
    /// The step's base point: the rubber band's start.
    pub base: Option<P2>,
    /// The drawing after the step, a copy; None when no preview was made
    /// (the command makes none, the step takes no pointer, a point
    /// modifier takes its points, or the step refuses the pointer).
    pub after: Option<Drafting>,
    /// The entities the step would add, in `after`.
    pub added: Vec<Handle>,
    /// The entities it would change: their new form in `after`, their
    /// form now in the drawing.
    pub changed: Vec<Handle>,
    /// The entities it would remove, in the drawing.
    pub removed: Vec<Handle>,
    /// Why the step refuses the pointer, in words.
    pub message: Option<String>,
    /// The object a click would pick at a step that takes entities of
    /// some types (an entity step's, or a point step's that takes an
    /// object too; mitcad#5562), to highlight: its handle and a drawing
    /// holding it as the step takes it (a polyline's segment alone).
    pub picked: Option<(Handle, Drafting)>,
}

impl Preview {
    /// Whether the step was given the pointer.
    pub fn previewed(&self) -> bool {
        self.after.is_some()
    }
}

impl CommandLine {
    /// What the running command's next step would do in `space` with the
    /// pointer at `at` (snapped), on `drafting` (the drawing as it is,
    /// with what the command has done): at a point step the point, at a
    /// distance or an angle step with a base point its distance or
    /// direction from the base, at an entity step `handle` picked at `at`
    /// (the entity under the pointer; None: the nearest one to `at`, as a
    /// typed pick), at a point step that takes an object too `handle` when
    /// the click would take it (mitcad#5562). Nothing changes, neither the
    /// drawing nor the command line.
    pub fn preview_at(
        &self,
        drafting: &Drafting,
        space: &SpaceId,
        at: P2,
        handle: Option<Handle>,
    ) -> Preview {
        let mut out = Preview::default();
        let Some(run) = self.running.as_ref() else {
            return out;
        };
        if run.space != *space {
            return out;
        }
        out.command = Some(run.def.id);
        let Some(request) = self.effective_request(drafting) else {
            return out;
        };
        out.ask = Some(request.ask);
        out.base = request.base;
        // A point modifier's points and a temporary tracking point are no
        // value of the command's step.
        if self.modifier.is_some()
            || self.snap == Some(SnapOverride::Tracking)
            || !run.def.previews()
            || !at.iter().all(|v| v.is_finite())
        {
            return out;
        }
        let Some(value) = pointer_value(&request, at, handle) else {
            return out;
        };
        // What the click would pick, highlighted (mitcad#5562).
        if let Value::Pick { handle, at } = value
            && !request.types.is_empty()
        {
            out.picked =
                crate::command::pick::picked_outline(drafting, space, handle, at, &request.types);
        }
        let parameters = Arc::clone(&self.parameters);
        let used_outside = Arc::clone(&self.used_outside);
        let viewport_frozen = Arc::clone(&self.viewport_frozen);
        // The command's own quick form of the step, on the drawing as it is.
        let mut after = drafting.clone();
        let own = {
            let mut cx = Context {
                drafting: &mut after,
                space: &run.space,
                viewport: run.viewport,
                parameters: &*parameters,
                used_outside: &used_outside,
                viewport_frozen: viewport_frozen.as_slice(),
            };
            run.command.preview(&value, &mut cx)
        };
        match own {
            Some(Ok(())) => {}
            Some(Err(message)) => {
                out.message = Some(message);
                return out;
            }
            None => {
                // The command started again on a copy of the drawing it
                // started on, given what it took, then the pointer's value.
                after = run.start.clone();
                let mut command = run.fresh(self.givens(false));
                let mut cx = Context {
                    drafting: &mut after,
                    space: &run.space,
                    viewport: run.viewport,
                    parameters: &*parameters,
                    used_outside: &used_outside,
                    viewport_frozen: viewport_frozen.as_slice(),
                };
                if feed(command.as_mut(), &mut cx, &run.taken, run.start_point).is_err() {
                    return out;
                }
                let token = cx.drafting.space(space).map(Store::content_token);
                let unkept = (!cx.drafting.constraints.is_empty()).then(|| cx.drafting.clone());
                match command.take(value, &mut cx) {
                    Err(message) => {
                        out.message = Some(message);
                        return out;
                    }
                    Ok(step) => {
                        if let Some(before) = &unkept {
                            crate::constraint::keep(before, cx.drafting);
                        }
                        // A step that draws nothing until the next ones
                        // are answered (Insert's scale and rotation, a
                        // text's height and text): those given as Enter
                        // gives them.
                        let drawn = cx.drafting.space(space).map(Store::content_token) != token;
                        if step == Step::Next && !drawn {
                            follow_defaults(command.as_mut(), &mut cx, token);
                        }
                    }
                }
            }
        }
        let empty = Store::new();
        let now = drafting.space(space).unwrap_or(&empty);
        let then = after.space(space).unwrap_or(&empty);
        (out.added, out.changed, out.removed) = changes(now, then);
        out.after = Some(after);
        out
    }
}

/// How many steps after the pointer's a preview answers as Enter would.
const FOLLOWED_STEPS: usize = 8;

/// The text a preview writes where the step after the pointer's asks for a
/// text (a text's or a multiline text's placement).
const PLACEHOLDER_TEXT: &str = "Text";

/// Gives the steps after the pointer's what Enter gives them (their
/// defaults; a placeholder at a text step without one) until one of them
/// draws in the space (its content token no longer `token`), the command
/// ends, a step asks for a point, an entity or a selection, or a step
/// refuses (its value taken back). At most [`FOLLOWED_STEPS`].
fn follow_defaults(command: &mut dyn Command, cx: &mut Context<'_>, token: Option<u64>) {
    let mut placeholder = true;
    for _ in 0..FOLLOWED_STEPS {
        let request = command.request(cx.drafting, cx.space);
        let value = match (request.ask, request.default) {
            (Ask::Point | Ask::Entity | Ask::Selection, _) => return,
            (_, Some(value)) => value,
            (Ask::Text, None) if placeholder => {
                placeholder = false;
                Value::Text(PLACEHOLDER_TEXT.to_string())
            }
            _ => return,
        };
        let saved = cx.drafting.clone();
        let unkept = (!cx.drafting.constraints.is_empty()).then(|| saved.clone());
        match command.take(value, cx) {
            Ok(step) => {
                if let Some(before) = &unkept {
                    crate::constraint::keep(before, cx.drafting);
                }
                let drawn = cx.drafting.space(cx.space).map(Store::content_token) != token;
                if step == Step::Done || drawn {
                    return;
                }
            }
            Err(_) => {
                *cx.drafting = saved;
                return;
            }
        }
    }
}

/// The value the pointer gives a request, as a click there gives it; None
/// where a click gives none (a text, a number, an option, a selection, a
/// distance or an angle without a base point).
fn pointer_value(request: &Request, at: P2, handle: Option<Handle>) -> Option<Value> {
    match (request.ask, request.base) {
        // A point step that takes an object too (mitcad#5562): the object
        // under the pointer when the snap gave one.
        (Ask::Point, _) => Some(match handle {
            Some(handle) if !request.types.is_empty() => Value::Pick { handle, at },
            _ => Value::Point(at),
        }),
        (Ask::Entity, _) => Some(match handle {
            Some(handle) => Value::Pick { handle, at },
            None => Value::Point(at),
        }),
        (Ask::Distance, Some(base)) => {
            Some(Value::Distance((at[0] - base[0]).hypot(at[1] - base[1])))
        }
        (Ask::Angle, Some(base)) if at != base => {
            Some(Value::Angle((at[1] - base[1]).atan2(at[0] - base[0])))
        }
        _ => None,
    }
}

/// Whether two forms of an entity are drawn alike: equal but for what
/// the view does not draw (its reactors and other applications' data, the
/// constraints that hold it), so that a line a new dimension is tied to is
/// no change to preview.
fn drawn_alike(a: &Entity, b: &Entity) -> bool {
    if a == b {
        return true;
    }
    if a.kind != b.kind {
        return false;
    }
    let bare = |e: &Entity| {
        let mut e = e.clone();
        e.common.attached = Default::default();
        e.constrained_by.clear();
        e
    };
    bare(a) == bare(b)
}

/// The entities `after` adds to `before`, changes and removes from it, in
/// draw order: only the chunks the two stores do not share (by content
/// token) are walked, so a copy edited in a few chunks costs those
/// chunks.
pub(crate) fn changes(
    before: &Store<Entity>,
    after: &Store<Entity>,
) -> (Vec<Handle>, Vec<Handle>, Vec<Handle>) {
    let before_tokens: HashSet<ChunkToken> = before.chunk_tokens().into_iter().collect();
    let after_tokens: HashSet<ChunkToken> = after.chunk_tokens().into_iter().collect();
    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut removed = Vec::new();
    for chunk in after.chunks() {
        if before_tokens.contains(&chunk.token()) {
            continue;
        }
        // The chunk at the same place before: an edit in place keeps the
        // entities where they were, so most are found there.
        let near: HashMap<Handle, &Arc<Entity>> = before
            .chunk(chunk.position())
            .map(|c| c.items().iter().map(|e| (e.handle(), e)).collect())
            .unwrap_or_default();
        for entity in chunk.items() {
            let h = entity.handle();
            match near.get(&h).copied().or_else(|| before.get(h)) {
                None => added.push(h),
                Some(old) if !Arc::ptr_eq(old, entity) && !drawn_alike(old, entity) => {
                    changed.push(h)
                }
                Some(_) => {}
            }
        }
    }
    for chunk in before.chunks() {
        if after_tokens.contains(&chunk.token()) {
            continue;
        }
        for entity in chunk.items() {
            if !after.contains(entity.handle()) {
                removed.push(entity.handle());
            }
        }
    }
    (added, changed, removed)
}
