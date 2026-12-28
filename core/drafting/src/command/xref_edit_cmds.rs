// SPDX-License-Identifier: MIT
//! External references clipped, opened and edited in place on the command
//! line (mitcad#5215), in the classic command lines' steps:
//!
//! - **Clip External Reference** (`XCLIP`, `XC`): block references or
//!   external references selected, then *New boundary* (the default),
//!   *On*, *Off*, *Delete* or *Generate Polyline*; a new boundary asks
//!   first whether to delete the old one of a reference clipped already
//!   (*Yes*, the default), then *Select Polyline*, *Polygonal* or
//!   *Rectangular* (the default), with *Invert Clip* switching to keep
//!   what lies outside before the boundary is given: two corners, points
//!   closed by Enter, or a closed polyline picked.
//! - **Clip Frame** (`XCLIPFRAME`): the drawing's clip frame, 0 (not
//!   shown), 1 (shown and plotted) or 2 (shown, not plotted).
//! - **Open Reference** (`XOPEN`): a reference picked (or *Name* and its
//!   name); on a nested reference the picked one or one nested under the
//!   point, the outermost the default; its file is opened by the app in a
//!   tab of its own ([`Command::opened`]).
//! - **Edit Reference** (`REFEDIT`): a reference picked, the nested one
//!   chosen as Open Reference's; it opens for editing where it shows.
//! - **Close Reference** (`REFCLOSE`): *Save* (the default) writes it back
//!   into its file, *Discard* writes nothing.
//!
//! Files are opened, read and written only where the caller lets the
//! command line do so ([`crate::xref::XrefFiles`]). The work is
//! `crate::xref::clip`'s and `crate::xref::edit`'s, which the JSON
//! commands call too.

use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value};
use crate::blocks::block_named;
use crate::entity::EntityKind;
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::xref::clip::{
    self, Boundary, ClipFrame, boundary_polyline, delete_clip, polyline_boundary, set_clip,
    set_clip_on,
};
use crate::xref::edit::{self, chain_name, references_at};
use crate::xref::{XrefFiles, is_xref};

/// Why a file cannot be opened or written here.
const NO_FILES: &str =
    "External references' drawing files cannot be opened or written from this command line here.";

fn files_of(files: &Option<Arc<XrefFiles>>) -> Result<&XrefFiles, String> {
    files.as_deref().ok_or_else(|| NO_FILES.to_string())
}

// --- Clip External Reference -------------------------------------------------------

/// What a clip does.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ClipAction {
    New,
    On,
    Off,
    Delete,
    Generate,
}

/// The kind of a new boundary.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Rectangle,
    Polygon,
    Polyline,
}

/// Clip External Reference.
#[derive(Default)]
pub struct ClipXrefCommand {
    references: Option<Vec<Handle>>,
    action: Option<ClipAction>,
    /// The old boundaries to be deleted first (asked when one has one).
    replace: Option<bool>,
    inverted: bool,
    shape: Option<Shape>,
    points: Vec<P2>,
    note: Option<String>,
}

pub fn make_clip_xref() -> Box<dyn Command> {
    Box::<ClipXrefCommand>::default()
}

impl ClipXrefCommand {
    /// Whether a reference selected has a boundary.
    fn any_clipped(&self, d: &Drafting, space: &SpaceId) -> bool {
        let Some(store) = d.space(space) else {
            return false;
        };
        self.references
            .iter()
            .flatten()
            .any(|h| store.get(*h).is_some_and(|e| e.common.xclip.is_some()))
    }

    /// Clips every reference selected by the boundary.
    fn clip_all(&mut self, cx: &mut Context<'_>, boundary: &Boundary) -> Result<Step, String> {
        let references = self.references.clone().unwrap_or_default();
        for h in &references {
            set_clip(cx.drafting, cx.space, *h, boundary, self.inverted)?;
        }
        self.note = Some(match references.len() {
            1 => "Clipped 1 reference.".to_string(),
            n => format!("Clipped {n} references."),
        });
        Ok(Step::Done)
    }
}

impl Command for ClipXrefCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        if self.references.is_none() {
            return Request::new(Ask::Selection, "Select block references to clip");
        }
        let Some(action) = self.action else {
            return Request::new(Ask::Choice, "Clipping option")
                .option("new", "New boundary")
                .option("on", "On")
                .option("off", "Off")
                .option("delete", "Delete")
                .option("polyline", "Generate Polyline")
                .default(Value::Option("new".to_string()));
        };
        debug_assert!(action == ClipAction::New);
        if self.replace.is_none() && self.any_clipped(drafting, space) {
            return Request::new(Ask::Choice, "Delete old boundary")
                .option("yes", "Yes")
                .option("no", "No")
                .default(Value::Option("yes".to_string()));
        }
        let Some(shape) = self.shape else {
            let invert = if self.inverted {
                "Invert Clip (off again)"
            } else {
                "Invert Clip"
            };
            let prompt = if self.inverted {
                "Boundary to keep what lies outside"
            } else {
                "Boundary"
            };
            return Request::new(Ask::Choice, prompt)
                .option("select", "Select Polyline")
                .option("polygonal", "Polygonal")
                .option("rectangular", "Rectangular")
                .option("invert", invert)
                .default(Value::Option("rectangular".to_string()));
        };
        match shape {
            Shape::Rectangle => match self.points.first() {
                None => Request::new(Ask::Point, "First corner"),
                Some(first) => Request::new(Ask::Point, "Opposite corner").base(Some(*first)),
            },
            Shape::Polygon => match self.points.last() {
                None => Request::new(Ask::Point, "First point"),
                Some(last) => Request::new(Ask::Point, "Next point").base(Some(*last)),
            },
            Shape::Polyline => Request::new(Ask::Entity, "Select a closed polyline"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(references) = &self.references else {
            let Value::Selection(handles) = value else {
                return Err("Select the block references in the view.".to_string());
            };
            let store = cx
                .drafting
                .space(cx.space)
                .ok_or_else(|| "The drawing has no such space.".to_string())?;
            let inserts: Vec<Handle> = handles
                .into_iter()
                .filter(|h| {
                    store
                        .get(*h)
                        .is_some_and(|e| matches!(e.kind, EntityKind::Insert(_)))
                })
                .collect();
            if inserts.is_empty() {
                return Err("Select block references or external references.".to_string());
            }
            self.references = Some(inserts);
            return Ok(Step::Next);
        };
        let references = references.clone();
        let Some(action) = self.action else {
            let Value::Option(id) = value else {
                return Err(
                    "Choose New boundary, On, Off, Delete or Generate Polyline.".to_string()
                );
            };
            let action = match id.as_str() {
                "new" => ClipAction::New,
                "on" => ClipAction::On,
                "off" => ClipAction::Off,
                "delete" => ClipAction::Delete,
                "polyline" => ClipAction::Generate,
                _ => {
                    return Err(
                        "Choose New boundary, On, Off, Delete or Generate Polyline.".to_string()
                    );
                }
            };
            self.action = Some(action);
            let mut done = 0;
            match action {
                ClipAction::New => return Ok(Step::Next),
                ClipAction::On | ClipAction::Off => {
                    for h in &references {
                        if set_clip_on(cx.drafting, cx.space, *h, action == ClipAction::On).is_ok()
                        {
                            done += 1;
                        }
                    }
                }
                ClipAction::Delete => {
                    for h in &references {
                        if delete_clip(cx.drafting, cx.space, *h)? {
                            done += 1;
                        }
                    }
                }
                ClipAction::Generate => {
                    for h in &references {
                        if boundary_polyline(cx.drafting, cx.space, *h).is_ok() {
                            done += 1;
                        }
                    }
                }
            }
            if done == 0 {
                return Err(if references.len() == 1 {
                    "The reference has no clip boundary.".to_string()
                } else {
                    "None of the references has a clip boundary.".to_string()
                });
            }
            self.note = Some(match (action, done) {
                (ClipAction::Generate, 1) => "Drew 1 boundary as a polyline.".to_string(),
                (ClipAction::Generate, n) => format!("Drew {n} boundaries as polylines."),
                (_, 1) => "Changed the clip of 1 reference.".to_string(),
                (_, n) => format!("Changed the clips of {n} references."),
            });
            return Ok(Step::Done);
        };
        debug_assert!(action == ClipAction::New);
        if self.replace.is_none() && self.any_clipped(cx.drafting, cx.space) {
            let Value::Option(id) = value else {
                return Err("Choose Yes or No.".to_string());
            };
            if id == "no" {
                // The old boundaries stay: nothing to do.
                self.replace = Some(false);
                return Ok(Step::Done);
            }
            self.replace = Some(true);
            for h in &references {
                delete_clip(cx.drafting, cx.space, *h)?;
            }
            return Ok(Step::Next);
        }
        let Some(shape) = self.shape else {
            let Value::Option(id) = value else {
                return Err(
                    "Choose Select Polyline, Polygonal, Rectangular or Invert Clip.".to_string(),
                );
            };
            self.shape = match id.as_str() {
                "select" => Some(Shape::Polyline),
                "polygonal" => Some(Shape::Polygon),
                "rectangular" => Some(Shape::Rectangle),
                "invert" => {
                    self.inverted = !self.inverted;
                    None
                }
                _ => {
                    return Err(
                        "Choose Select Polyline, Polygonal, Rectangular or Invert Clip."
                            .to_string(),
                    );
                }
            };
            return Ok(Step::Next);
        };
        match shape {
            Shape::Rectangle => {
                let Value::Point(p) = value else {
                    return Err("Give the corner.".to_string());
                };
                let Some(first) = self.points.first().copied() else {
                    self.points.push(p);
                    return Ok(Step::Next);
                };
                self.clip_all(cx, &Boundary::Rectangle(first, p))
            }
            Shape::Polygon => match value {
                Value::Point(p) => {
                    self.points.push(p);
                    Ok(Step::Next)
                }
                Value::Enter => {
                    let boundary = Boundary::Polygon(self.points.clone());
                    self.clip_all(cx, &boundary)
                }
                _ => Err("Give the next point, or press Enter to close the boundary.".to_string()),
            },
            Shape::Polyline => {
                let handle = match value {
                    Value::Pick { handle, .. } => handle,
                    _ => return Err("Click a closed polyline.".to_string()),
                };
                let e = cx
                    .drafting
                    .space(cx.space)
                    .and_then(|s| s.get(handle))
                    .ok_or_else(|| "Select a closed polyline.".to_string())?;
                let points = polyline_boundary(e)?;
                self.clip_all(cx, &Boundary::Polygon(points))
            }
        }
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

// --- Clip Frame ----------------------------------------------------------------------

/// Clip Frame (`XCLIPFRAME`): the drawing's clip frame setting.
pub struct ClipFrameCommand;

pub fn make_clip_frame() -> Box<dyn Command> {
    Box::new(ClipFrameCommand)
}

impl Command for ClipFrameCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let current = clip::clip_frame(&drafting.header).code() as f64;
        Request::new(
            Ask::Number,
            "Clip frame: 0 not shown, 1 shown and plotted, 2 shown and not plotted",
        )
        .default(Value::Number(current))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let wrong = || "The clip frame is 0, 1 or 2.".to_string();
        let Value::Number(n) = value else {
            return match value {
                Value::Enter => Ok(Step::Done),
                _ => Err(wrong()),
            };
        };
        if n.fract() != 0.0 {
            return Err(wrong());
        }
        let frame = ClipFrame::from_code(n as i64).ok_or_else(wrong)?;
        if clip::clip_frame(&cx.drafting.header) != frame {
            clip::set_clip_frame(cx.drafting.header_mut(), frame);
        }
        Ok(Step::Done)
    }
}

// --- Picking a reference, nested ones too ------------------------------------------

/// A reference picked at a point, and the nested one chosen under it.
#[derive(Default)]
struct PickedReference {
    /// The chains of references under the point (outermost first), once
    /// picked.
    chains: Option<Vec<Vec<Handle>>>,
    /// The chain chosen.
    chosen: Option<Vec<Handle>>,
}

impl PickedReference {
    /// The request of its step, None once chosen.
    fn request(&self, drafting: &Drafting, space: &SpaceId, what: &str) -> Option<Request> {
        if self.chosen.is_some() {
            return None;
        }
        let Some(chains) = &self.chains else {
            return Some(Request::new(Ask::Point, what));
        };
        let mut request =
            Request::new(Ask::Choice, "Reference: the picked one or one nested in it");
        for (i, chain) in chains.iter().enumerate() {
            let name = chain_name(drafting, space, chain).unwrap_or_default();
            request = request.option(&format!("r{i}"), &name);
        }
        Some(request.default(Value::Option("r0".to_string())))
    }

    /// Takes a point or a choice; whether a chain is chosen now.
    fn take(&mut self, value: Value, d: &Drafting, space: &SpaceId) -> Result<bool, String> {
        match &self.chains {
            None => {
                let Value::Point(p) = value else {
                    return Err("Click an external reference.".to_string());
                };
                let chains = references_at(d, space, p);
                match chains.len() {
                    0 => Err("No external reference is there.".to_string()),
                    1 => {
                        self.chosen = chains.into_iter().next();
                        Ok(true)
                    }
                    _ => {
                        self.chains = Some(chains);
                        Ok(false)
                    }
                }
            }
            Some(chains) => {
                let Value::Option(id) = value else {
                    return Err("Choose one of the references.".to_string());
                };
                let chosen = id
                    .strip_prefix('r')
                    .and_then(|n| n.parse::<usize>().ok())
                    .and_then(|i| chains.get(i))
                    .ok_or_else(|| "Choose one of the references.".to_string())?;
                self.chosen = Some(chosen.clone());
                Ok(true)
            }
        }
    }
}

// --- Open Reference ------------------------------------------------------------------

/// Open Reference.
#[derive(Default)]
pub struct OpenXrefCommand {
    by_name: bool,
    picked: PickedReference,
    files: Option<Arc<XrefFiles>>,
    opened: Option<String>,
}

pub fn make_open_xref() -> Box<dyn Command> {
    Box::<OpenXrefCommand>::default()
}

/// The file of the external reference named `typed`, for Open Reference.
pub(super) fn file_named(d: &Drafting, typed: &str, files: &XrefFiles) -> Result<String, String> {
    let block = block_named(&d.tables, typed)
        .filter(|h| d.tables.blocks.get(*h).is_some_and(is_xref))
        .ok_or_else(|| format!("The drawing has no external reference “{}”.", typed.trim()))?;
    let file = edit::file_of_block(d, block, files)?;
    Ok(file.to_string_lossy().into_owned())
}

impl Command for OpenXrefCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        if self.by_name {
            return Request::new(Ask::Text, "Reference name");
        }
        self.picked
            .request(drafting, space, "Select an external reference")
            .map(|r| {
                if self.picked.chains.is_none() {
                    r.option("name", "Name")
                } else {
                    r
                }
            })
            .unwrap_or_else(|| Request::new(Ask::Choice, "Reference"))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if let Value::Option(id) = &value
            && id == "name"
            && !self.by_name
            && self.picked.chains.is_none()
        {
            self.by_name = true;
            return Ok(Step::Next);
        }
        let files = files_of(&self.files)?;
        if self.by_name {
            let Value::Text(typed) = value else {
                return Err("Type the external reference's name.".to_string());
            };
            self.opened = Some(file_named(cx.drafting, &typed, files)?);
            return Ok(Step::Done);
        }
        if !self.picked.take(value, cx.drafting, cx.space)? {
            return Ok(Step::Next);
        }
        let chain = self.picked.chosen.clone().unwrap_or_default();
        let file = edit::reference_file(cx.drafting, cx.space, &chain, files)?;
        self.opened = Some(file.to_string_lossy().into_owned());
        Ok(Step::Done)
    }

    fn given_files(&mut self, files: Option<Arc<XrefFiles>>) {
        self.files = files;
    }

    fn opened(&self) -> Option<String> {
        self.opened.clone()
    }
}

// --- Edit Reference and Close Reference ------------------------------------------------

/// Edit Reference.
#[derive(Default)]
pub struct EditXrefCommand {
    picked: PickedReference,
    files: Option<Arc<XrefFiles>>,
}

pub fn make_edit_xref() -> Box<dyn Command> {
    Box::<EditXrefCommand>::default()
}

impl Command for EditXrefCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        self.picked
            .request(drafting, space, "Select an external reference to edit")
            .unwrap_or_else(|| Request::new(Ask::Choice, "Reference"))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        // Refused before a point is asked for further.
        if let Some(e) = cx.drafting.block_edit() {
            return Err(if e.xref.is_some() {
                edit::CLOSE_FIRST.to_string()
            } else {
                "A block is being edited in place: close it with Close Block first.".to_string()
            });
        }
        let files = files_of(&self.files)?;
        if !self.picked.take(value, cx.drafting, cx.space)? {
            return Ok(Step::Next);
        }
        let chain = self.picked.chosen.clone().unwrap_or_default();
        edit::open_edit(cx.drafting, cx.space, &chain, files)?;
        Ok(Step::Done)
    }

    fn given_files(&mut self, files: Option<Arc<XrefFiles>>) {
        self.files = files;
    }
}

/// Close Reference: Save or Discard; Save asks before it leaves out a 3D
/// body of a `.dwg` that cannot go back unchanged (mitcad#6601).
#[derive(Default)]
pub struct CloseXrefCommand {
    files: Option<Arc<XrefFiles>>,
    note: Option<String>,
    /// Save asked about 3D bodies: what it said.
    asks: Option<String>,
}

pub fn make_close_xref() -> Box<dyn Command> {
    Box::<CloseXrefCommand>::default()
}

/// What Save wrote, in words.
pub(crate) fn saved_note(saved: &edit::Saved) -> String {
    let file = saved
        .file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let backup = saved
        .backup
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let count = |n: usize, one: &str, many: &str| {
        if n == 1 {
            format!("1 {one}")
        } else {
            format!("{n} {many}")
        }
    };
    let mut note = format!(
        "Saved {} into {file}: {} changed, {} added, {} erased; {} loaded again. Its previous \
         content is kept as {backup}.",
        saved.name,
        count(saved.changed, "entity", "entities"),
        count(saved.added, "entity", "entities"),
        count(saved.erased, "entity", "entities"),
        count(saved.reloaded, "reference", "references"),
    );
    if saved.bodies_left_out > 0 {
        note.push_str(&format!(
            " 3D items left out, as they could not be put back unchanged: {}.",
            saved.bodies_left_out
        ));
    }
    note
}

impl Command for CloseXrefCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.asks.is_some() {
            return Request::new(Ask::Choice, "Save without this 3D content")
                .option("yes", "Yes")
                .option("no", "No")
                .default(Value::Option("no".to_string()));
        }
        Request::new(Ask::Choice, "The reference's changes")
            .option("save", "Save")
            .option("discard", "Discard")
            .default(Value::Option("save".to_string()))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let (save, leave_out) = match (value, self.asks.is_some()) {
            (Value::Option(id), true) if id == "yes" => (true, true),
            (Value::Option(id), true) if id == "no" => {
                self.note = Some(
                    "The reference was not saved: nothing was written and its edit stays open."
                        .to_string(),
                );
                return Ok(Step::Done);
            }
            (_, true) => return Err("Choose Yes or No.".to_string()),
            (Value::Option(id), false) if id == "save" => (true, false),
            (Value::Option(id), false) if id == "discard" => (false, false),
            _ => return Err("Choose Save or Discard.".to_string()),
        };
        let files = self.files.as_deref();
        let saved = match edit::close_edit_or_ask(cx.drafting, save, files, leave_out) {
            Ok(saved) => saved,
            Err(edit::NotSaved::AsksAboutBodies(which)) => {
                self.note = Some(which.clone());
                self.asks = Some(which);
                return Ok(Step::Next);
            }
            Err(edit::NotSaved::Refused(why)) => return Err(why),
        };
        self.note = Some(match saved {
            Some(saved) => saved_note(&saved),
            None => "Discarded the reference's changes: its file was not written.".to_string(),
        });
        Ok(Step::Done)
    }

    fn given_files(&mut self, files: Option<Arc<XrefFiles>>) {
        self.files = files;
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

#[cfg(test)]
#[path = "xref_edit_cmds_tests.rs"]
mod tests;
