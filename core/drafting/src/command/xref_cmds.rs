// SPDX-License-Identifier: MIT
//! External references and dynamic blocks' visibility states on the
//! command line (mitcad#4755), in the classic command lines' steps:
//!
//! - **Attach External Reference** (`XATTACH`, `XA`): the drawing file, the
//!   reference type (Attachment or Overlay), the insertion point, the
//!   scale and the rotation; the reference is named after the file.
//! - **External References** (`XREF`, `XR`): Attach (as XATTACH), Reload,
//!   Bind (Bind or Insert) and Detach, a reference by its name (the only
//!   one offered as the default).
//! - **Visibility State**: a dynamic block's reference picked, then one of
//!   its block's states (the one it shows offered as the default).
//!
//! The files are read only where the caller lets the command line read
//! them ([`crate::xref::XrefFiles`], given through
//! [`Command::given_files`]): the app does, an external client does not.
//! An attached drawing comes with its own attachments as nested references
//! ([`crate::xref::read_reference`], mitcad#5192); the note says how many
//! of them were not found.
//! The work is `crate::xref`'s and `crate::dynamic`'s, so that the command
//! line and the JSON commands do the same.

use std::path::PathBuf;
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value};
use crate::blocks::{InsertSpec, block_named, reference_at};
use crate::dynamic::{reference, set_visibility_state, visibility_states};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::xref::{
    self, BindMode, Loading, ReadReference, XrefFiles, is_drawing_file, is_xref, read_reference,
};

/// Why a file cannot be read here.
const NO_FILES: &str =
    "External references are read from drawing files, which this command line cannot open here.";

/// The files, or the refusal.
fn files_of(files: &Option<Arc<XrefFiles>>) -> Result<&XrefFiles, String> {
    files.as_deref().ok_or_else(|| NO_FILES.to_string())
}

// --- Attach -----------------------------------------------------------------

/// The steps of an attachment: the file, its type, where it is placed.
#[derive(Default)]
struct AttachSteps {
    file: Option<PathBuf>,
    overlay: Option<bool>,
    at: Option<P2>,
    scale: Option<f64>,
    note: Option<String>,
}

impl AttachSteps {
    fn request(&self) -> Request {
        if self.file.is_none() {
            return Request::new(Ask::Text, "Drawing file to attach");
        }
        if self.overlay.is_none() {
            return Request::new(Ask::Choice, "Reference type")
                .option("attachment", "Attachment")
                .option("overlay", "Overlay")
                .default(Value::Option("attachment".to_string()));
        }
        let Some(at) = self.at else {
            return Request::new(Ask::Point, "Insertion point").default(Value::Point([0.0, 0.0]));
        };
        if self.scale.is_none() {
            return Request::new(Ask::Number, "Scale").default(Value::Number(1.0));
        }
        Request::new(Ask::Angle, "Rotation")
            .default(Value::Angle(0.0))
            .base(Some(at))
    }

    fn take(
        &mut self,
        value: Value,
        cx: &mut Context<'_>,
        files: &Option<Arc<XrefFiles>>,
    ) -> Result<Step, String> {
        let Some(file) = &self.file else {
            let files = files_of(files)?;
            let Value::Text(typed) = value else {
                return Err("Type the drawing file's path.".to_string());
            };
            let file = files.file(&typed);
            if !is_drawing_file(&file) {
                return Err(format!(
                    "“{}” is no .dxf or .dwg file that is there.",
                    typed.trim()
                ));
            }
            self.file = Some(file);
            return Ok(Step::Next);
        };
        if self.overlay.is_none() {
            let Value::Option(id) = value else {
                return Err("Choose Attachment or Overlay.".to_string());
            };
            self.overlay = Some(id == "overlay");
            return Ok(Step::Next);
        }
        let Some(at) = self.at else {
            let Value::Point(p) = value else {
                return Err("Give the insertion point.".to_string());
            };
            self.at = Some(p);
            return Ok(Step::Next);
        };
        let Some(scale) = self.scale else {
            let Value::Number(s) = value else {
                return Err("Type the scale.".to_string());
            };
            if !(s.is_finite() && s > 0.0) {
                return Err("The scale is a number above 0.".to_string());
            }
            self.scale = Some(s);
            return Ok(Step::Next);
        };
        let Value::Angle(rotation) = value else {
            return Err("Give the rotation.".to_string());
        };
        let files = files_of(files)?;
        let file = file.clone();
        let read = read_reference(&file)?;
        let name = xref::free_name(cx.drafting, &file)
            .ok_or_else(|| "The file's name cannot be a block's name.".to_string())?;
        let loaded = xref::attach(
            cx.drafting,
            &name,
            &files.stored(&file),
            &read.drafting,
            self.overlay == Some(true),
        )?;
        xref::edit::set_stamp(cx.drafting, loaded.block, &read.stamp);
        let mut spec = InsertSpec::at(loaded.block, at);
        spec.scale = [scale, scale];
        spec.rotation = rotation;
        let common = cx.drafting.new_common();
        cx.drafting.insert_block(cx.space, common, &spec)?;
        self.note = Some(with_notes(
            format!(
                "Attached {name}: {} entities{}.",
                loaded.entities,
                left_out(loaded.left_out)
            ),
            &read.nested,
        ));
        Ok(Step::Done)
    }
}

/// A note with what loading the drawing's nested references found that a
/// person is told: those not found (mitcad#5192).
fn with_notes(note: String, nested: &Loading) -> String {
    let told = nested.notes(true);
    if told.is_empty() {
        return note;
    }
    format!("{note} {}", told.join(" "))
}

/// What a load left out, said after its count.
fn left_out(n: usize) -> String {
    match n {
        0 => String::new(),
        1 => ", 1 left out".to_string(),
        n => format!(", {n} left out"),
    }
}

/// Attach External Reference.
#[derive(Default)]
pub struct AttachXrefCommand {
    steps: AttachSteps,
    files: Option<Arc<XrefFiles>>,
}

pub fn make_attach_xref() -> Box<dyn Command> {
    Box::<AttachXrefCommand>::default()
}

impl Command for AttachXrefCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        self.steps.request()
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.steps.take(value, cx, &self.files)
    }

    fn given_files(&mut self, files: Option<Arc<XrefFiles>>) {
        self.files = files;
    }

    fn note(&self) -> Option<String> {
        self.steps.note.clone()
    }
}

// --- External References -----------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Attach,
    Reload,
    Bind,
    Detach,
    /// Open Reference by the reference's name (mitcad#5215).
    Open,
}

/// External References: Attach, Reload, Bind, Detach and Open.
#[derive(Default)]
pub struct XrefCommand {
    action: Option<Action>,
    attach: AttachSteps,
    reference: Option<Handle>,
    files: Option<Arc<XrefFiles>>,
    note: Option<String>,
    /// The file Open asks the app to open (mitcad#5215).
    opened: Option<String>,
}

pub fn make_xref() -> Box<dyn Command> {
    Box::<XrefCommand>::default()
}

/// The drawing's external references, in the blocks' order.
fn xrefs(d: &Drafting) -> Vec<(Handle, String)> {
    d.tables
        .blocks
        .iter()
        .filter(|b| is_xref(b))
        .map(|b| (b.handle, b.name.clone()))
        .collect()
}

impl XrefCommand {
    /// The reference's drawing read again from its file, with its nested
    /// references.
    fn source(&self, d: &Drafting, block: Handle) -> Result<ReadReference, String> {
        let files = files_of(&self.files)?;
        let path = d
            .tables
            .blocks
            .get(block)
            .map(|b| b.xref_path.clone())
            .unwrap_or_default();
        let file = files.file(&path);
        if !is_drawing_file(&file) {
            return Err("The external reference's file is not there.".to_string());
        }
        read_reference(&file)
    }

    /// The reference's name.
    fn name(d: &Drafting, block: Handle) -> String {
        d.tables
            .blocks
            .get(block)
            .map(|b| b.name.clone())
            .unwrap_or_default()
    }
}

impl Command for XrefCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let Some(action) = self.action else {
            return Request::new(Ask::Choice, "External references")
                .option("attach", "Attach")
                .option("reload", "Reload")
                .option("bind", "Bind")
                .option("detach", "Detach")
                .option("open", "Open")
                .default(Value::Option("attach".to_string()));
        };
        if action == Action::Attach {
            return self.attach.request();
        }
        if self.reference.is_none() {
            let request = Request::new(Ask::Text, "Reference name");
            let all = xrefs(drafting);
            return match all.as_slice() {
                [(_, only)] => request.default(Value::Text(only.clone())),
                _ => request,
            };
        }
        Request::new(Ask::Choice, "Bind type")
            .option("bind", "Bind")
            .option("insert", "Insert")
            .default(Value::Option("bind".to_string()))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(action) = self.action else {
            let Value::Option(id) = value else {
                return Err("Choose Attach, Reload, Bind, Detach or Open.".to_string());
            };
            self.action = Some(match id.as_str() {
                "attach" => Action::Attach,
                "reload" => Action::Reload,
                "bind" => Action::Bind,
                "detach" => Action::Detach,
                "open" => Action::Open,
                _ => return Err("Choose Attach, Reload, Bind, Detach or Open.".to_string()),
            });
            return Ok(Step::Next);
        };
        if action == Action::Attach {
            let step = self.attach.take(value, cx, &self.files)?;
            self.note = self.attach.note.clone();
            return Ok(step);
        }
        let Some(block) = self.reference else {
            let Value::Text(typed) = value else {
                return Err("Type the external reference's name.".to_string());
            };
            // An attached image or PDF page is detached by its name too
            // (mitcad#5219).
            if action == Action::Detach
                && block_named(&cx.drafting.tables, &typed).is_none()
                && let Some(done) = super::image_cmds::detach_named(cx.drafting, &typed)
            {
                self.note = Some(done?);
                return Ok(Step::Done);
            }
            let block = block_named(&cx.drafting.tables, &typed)
                .filter(|h| cx.drafting.tables.blocks.get(*h).is_some_and(is_xref))
                .ok_or_else(|| {
                    format!("The drawing has no external reference “{}”.", typed.trim())
                })?;
            let name = Self::name(cx.drafting, block);
            match action {
                Action::Open => {
                    let files = files_of(&self.files)?;
                    self.opened = Some(super::xref_edit_cmds::file_named(
                        cx.drafting,
                        &typed,
                        files,
                    )?);
                    return Ok(Step::Done);
                }
                Action::Reload => {
                    let read = self.source(cx.drafting, block)?;
                    let loaded = xref::reload(cx.drafting, block, &read.drafting)?;
                    xref::edit::set_stamp(cx.drafting, block, &read.stamp);
                    self.note = Some(with_notes(
                        format!(
                            "Reloaded {name}: {} entities{}.",
                            loaded.entities,
                            left_out(loaded.left_out)
                        ),
                        &read.nested,
                    ));
                    return Ok(Step::Done);
                }
                Action::Detach => {
                    let n = xref::detach(cx.drafting, block)?;
                    let references = if n == 1 {
                        "1 reference".to_string()
                    } else {
                        format!("{n} references")
                    };
                    self.note = Some(format!("Detached {name} and its {references}."));
                    return Ok(Step::Done);
                }
                _ => {
                    self.reference = Some(block);
                    return Ok(Step::Next);
                }
            }
        };
        let Value::Option(id) = value else {
            return Err("Choose Bind or Insert.".to_string());
        };
        let mode = if id == "insert" {
            BindMode::Insert
        } else {
            BindMode::Bind
        };
        let source = match mode {
            BindMode::Insert => Some(self.source(cx.drafting, block)?.drafting),
            BindMode::Bind => None,
        };
        let name = Self::name(cx.drafting, block);
        xref::bind(cx.drafting, block, mode, source.as_ref())?;
        self.note = Some(format!("Bound {name} as a block of the drawing."));
        Ok(Step::Done)
    }

    fn given_files(&mut self, files: Option<Arc<XrefFiles>>) {
        self.files = files;
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }

    fn opened(&self) -> Option<String> {
        self.opened.clone()
    }
}

// --- Visibility State ----------------------------------------------------------

/// Visibility State: the state a dynamic block's reference shows.
#[derive(Default)]
pub struct VisibilityStateCommand {
    reference: Option<Handle>,
}

pub fn make_visibility_state() -> Box<dyn Command> {
    Box::<VisibilityStateCommand>::default()
}

impl Command for VisibilityStateCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        let Some(h) = self.reference else {
            return Request::new(Ask::Point, "Select a dynamic block reference");
        };
        let e = drafting.space(space).and_then(|s| s.get(h));
        let mut request = Request::new(Ask::Choice, "Visibility state");
        let Some(e) = e else {
            return request;
        };
        for state in visibility_states(drafting, e).unwrap_or_default() {
            request = request.option(&state, &state);
        }
        match reference(drafting, e).and_then(|r| r.visibility_state) {
            Some(current) => request.default(Value::Option(current)),
            None => request,
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(h) = self.reference else {
            let Value::Point(p) = value else {
                return Err("Click a dynamic block's reference.".to_string());
            };
            let store = cx
                .drafting
                .space(cx.space)
                .ok_or_else(|| "The drawing has no such space.".to_string())?;
            let h =
                reference_at(store, p).ok_or_else(|| "No block reference is there.".to_string())?;
            let shows_states = store
                .get(h)
                .and_then(|e| visibility_states(cx.drafting, e))
                .is_some_and(|s| !s.is_empty());
            if !shows_states {
                return Err(
                    "The block reference has no visibility states MitCad can read.".to_string(),
                );
            }
            self.reference = Some(h);
            return Ok(Step::Next);
        };
        let Value::Option(state) = value else {
            return Err("Choose one of the block's visibility states.".to_string());
        };
        set_visibility_state(cx.drafting, cx.space, h, &state)?;
        Ok(Step::Done)
    }
}
