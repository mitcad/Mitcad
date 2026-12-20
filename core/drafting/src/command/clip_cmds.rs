// SPDX-License-Identifier: MIT
//! CopyClip, CopyBase and PasteClip (mitcad#4750): entities to the
//! clipboard and back, within a drawing and between drawings and
//! designs ([`crate::clipboard`]).
//!
//! - CopyClip: the entities selected (as every command selects them,
//!   mitcad#4739); the base point is the lower left corner of their
//!   extents.
//! - CopyBase: a base point, then the entities selected.
//! - PasteClip: the insertion point, where the base point goes.
//!
//! The command line keeps the clipboard ([`super::CommandLine::clipboard`]):
//! a copy that finishes puts its clip there and in its response, for the
//! app's system clipboard; the app gives a clip from another design back
//! ([`super::CommandLine::set_clipboard`]).

use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::select::selected;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::clipboard::{self, Clip};
use crate::space::{Drafting, SpaceId};

pub(super) fn make_copy_clip() -> Box<dyn Command> {
    Box::new(CopyClip {
        base: None,
        with_base: false,
        clip: None,
    })
}

pub(super) fn make_copy_base() -> Box<dyn Command> {
    Box::new(CopyClip {
        base: None,
        with_base: true,
        clip: None,
    })
}

pub(super) fn make_paste_clip() -> Box<dyn Command> {
    Box::new(PasteClip { clipboard: None })
}

/// CopyClip and CopyBase.
struct CopyClip {
    /// CopyBase's base point once given.
    base: Option<P2>,
    /// CopyBase: the base point is asked first.
    with_base: bool,
    /// The clip, once copied.
    clip: Option<Clip>,
}

impl Command for CopyClip {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.with_base && self.base.is_none() {
            return Request::new(Ask::Point, "Base point");
        }
        Request::new(Ask::Selection, "Select the entities to copy")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.with_base && self.base.is_none() {
            let Value::Point(p) = value else {
                return Err("Give the base point.".to_string());
            };
            self.base = Some(p);
            return Ok(Step::Next);
        }
        let handles = selected(value, cx.drafting, cx.space, |_| None)?;
        let base = self
            .base
            .unwrap_or_else(|| clipboard::lower_left(cx.drafting, cx.space, &handles));
        self.clip = Some(clipboard::copy(cx.drafting, cx.space, &handles, base)?);
        Ok(Step::Done)
    }

    fn copied(&self) -> Option<Clip> {
        self.clip.clone()
    }
}

/// PasteClip.
struct PasteClip {
    clipboard: Option<Arc<Clip>>,
}

impl Command for PasteClip {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Point, "Insertion point")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Value::Point(at) = value else {
            return Err("Give the insertion point.".to_string());
        };
        let Some(clip) = &self.clipboard else {
            return Err(
                "The clipboard holds no drafting entities: copy some first, or press Esc."
                    .to_string(),
            );
        };
        clipboard::paste(cx.drafting, cx.space, clip, at)?;
        Ok(Step::Done)
    }

    fn given_clipboard(&mut self, clip: Option<Arc<Clip>>) {
        self.clipboard = clip;
    }
}

#[cfg(test)]
#[path = "clip_cmds/tests.rs"]
mod tests;
