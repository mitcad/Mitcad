// SPDX-License-Identifier: MIT
//! Write Block (`WBLOCK`, `W`; mitcad#5223) on the command line, in the
//! classic command line's steps:
//!
//! 1. The source: **Block** (a block by its name, the drawing's blocks
//!    offered), **Objects** (the default: a base point, the objects, unless
//!    they were selected before the command, and what happens to the
//!    originals: **Retain**, the default, **Convert to block** or
//!    **Delete from drawing**) or **Entire drawing** (the model space).
//! 2. The file: a path typed, relative to the design's folder as Attach
//!    External Reference takes it; `.dxf` added when it has no extension.
//!    A file that is there is replaced only after a Yes.
//! 3. The DXF version: the drawing's own (the default) or one of those the
//!    export writes (mitcad#5131).
//!
//! The file is written with only what its entities use
//! ([`crate::dxf::write_wblock`]); Convert to block makes the objects a
//! block named after the file, placed where they were. Files are written
//! only where the caller lets the command line reach them
//! ([`crate::xref::XrefFiles`]): the app does, an external client does
//! not (`drafting_export_dxf` writes the same there).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::select::selected;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::blocks::{Originals, block_named, check_block_name};
use crate::dxf::{DxfVersion, WblockPaths, WblockSource, version, write_wblock};
use crate::handle::Handle;
use crate::modify;
use crate::space::{Drafting, SpaceId};
use crate::xref::{XrefFiles, is_xref};

/// Why no file can be written here.
const NO_FILES: &str = "Write Block writes a drawing file, which this command line cannot do here.";

/// What is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Block,
    Objects,
    Entire,
}

/// The command `wblock`.
#[derive(Default)]
pub struct WblockCommand {
    files: Option<Arc<XrefFiles>>,
    /// The selection there was as the command started (noun-verb).
    selection: Vec<Handle>,
    source: Option<Source>,
    block: Option<Handle>,
    base: Option<P2>,
    handles: Option<Vec<Handle>>,
    originals: Option<Originals>,
    file: Option<PathBuf>,
    /// The file is there: replaced only after a Yes.
    replace: Option<bool>,
    note: Option<String>,
}

pub fn make_wblock() -> Box<dyn Command> {
    Box::<WblockCommand>::default()
}

/// The blocks a person can write by name: named, no external reference.
fn writable_blocks(d: &Drafting) -> Vec<String> {
    let mut names: Vec<String> = d
        .tables
        .blocks
        .iter()
        .filter(|b| !b.anonymous && !is_xref(b) && !b.name.starts_with('*'))
        .map(|b| b.name.clone())
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    names
}

/// The drawing's own version, when it is one the writer writes.
fn own_version(d: &Drafting) -> Option<DxfVersion> {
    DxfVersion::of_code(&version(d))
}

impl WblockCommand {
    /// The objects written: those selected at the step, else those selected
    /// before the command.
    fn objects(&self) -> Option<&[Handle]> {
        match &self.handles {
            Some(h) => Some(h),
            None if !self.selection.is_empty() => Some(&self.selection),
            None => None,
        }
    }

    /// The file a typed path names: with `.dxf` when it has no extension;
    /// another extension refused.
    fn file_of(&self, typed: &str) -> Result<PathBuf, String> {
        let files = self.files.as_deref().ok_or_else(|| NO_FILES.to_string())?;
        let typed = typed.trim();
        if typed.is_empty() {
            return Err("Type the file's name.".to_string());
        }
        let mut file = files.file(typed);
        let extension = file.extension().map(|e| e.to_string_lossy().to_lowercase());
        match extension {
            None => {
                file.set_extension("dxf");
            }
            Some(e) if e == "dxf" => {}
            Some(e) if e == "dwg" => {
                return Err(
                    "Write Block writes .dxf files; type a name ending in .dxf.".to_string()
                );
            }
            Some(_) => return Err("Type a name ending in .dxf.".to_string()),
        }
        if file
            .file_stem()
            .is_none_or(|s| s.to_string_lossy().trim().is_empty())
        {
            return Err("Type the file's name.".to_string());
        }
        if file
            .parent()
            .is_some_and(|p| !p.as_os_str().is_empty() && !p.is_dir())
        {
            return Err("The file's folder is not there.".to_string());
        }
        Ok(file)
    }

    /// Writes the file and does with the originals as chosen.
    fn write(&mut self, cx: &mut Context<'_>, chosen: Option<DxfVersion>) -> Result<(), String> {
        let (Some(file), Some(source)) = (self.file.clone(), self.source) else {
            return Err("Type the file's name.".to_string());
        };
        let what = match source {
            Source::Block => WblockSource::Block(self.block.unwrap_or(Handle::NONE)),
            Source::Objects => WblockSource::Objects {
                space: cx.space.clone(),
                handles: self.objects().unwrap_or_default().to_vec(),
                base: self.base.unwrap_or([0.0, 0.0]),
            },
            Source::Entire => WblockSource::Entire,
        };
        let paths = WblockPaths {
            design: self.files.as_deref().and_then(|f| f.folder.clone()),
            folder: file.parent().map(Path::to_path_buf),
        };
        let (bytes, _) = write_wblock(cx.drafting, &what, &paths, chosen)?;
        let mut done = format!("Wrote {}", shown_name(&file));
        if let WblockSource::Objects { handles, base, .. } = &what {
            match self.originals.unwrap_or(Originals::Keep) {
                Originals::Keep => {}
                Originals::Convert => {
                    let name = block_name_of(&file);
                    cx.drafting.define_block(
                        cx.space,
                        &name,
                        *base,
                        handles,
                        Originals::Convert,
                    )?;
                    done.push_str(&format!(", and the objects are now the block {name}"));
                }
                Originals::Delete => {
                    modify::erase(cx.drafting, cx.space, handles);
                    done.push_str(", and the objects were deleted from the drawing");
                }
            }
        }
        std::fs::write(&file, bytes).map_err(|e| format!("The file could not be written: {e}."))?;
        done.push('.');
        self.note = Some(done);
        Ok(())
    }
}

/// A file's name as a person sees it.
fn shown_name(file: &Path) -> String {
    file.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The name of the block Convert to block makes: the file's, without its
/// extension.
fn block_name_of(file: &Path) -> String {
    file.file_stem()
        .map(|n| n.to_string_lossy().trim().to_string())
        .unwrap_or_default()
}

impl Command for WblockCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let Some(source) = self.source else {
            return Request::new(Ask::Choice, "Source")
                .option("block", "Block")
                .option("objects", "Objects")
                .option("entire", "Entire drawing")
                .default(Value::Option("objects".to_string()));
        };
        match source {
            Source::Block if self.block.is_none() => {
                let mut request = Request::new(Ask::Text, "Block name");
                for name in writable_blocks(drafting) {
                    request = request.option(&name, &name);
                }
                return request;
            }
            Source::Objects if self.base.is_none() => {
                return Request::new(Ask::Point, "Base point").default(Value::Point([0.0, 0.0]));
            }
            Source::Objects if self.objects().is_none() => {
                return Request::new(Ask::Selection, "Select objects");
            }
            Source::Objects if self.originals.is_none() => {
                return Request::new(Ask::Choice, "Originals")
                    .option("retain", "Retain")
                    .option("convert", "Convert to block")
                    .option("delete", "Delete from drawing")
                    .default(Value::Option("retain".to_string()));
            }
            _ => {}
        }
        if self.file.is_none() {
            return Request::new(Ask::Text, "File name and path");
        }
        if self.replace.is_none() && self.file.as_deref().is_some_and(Path::exists) {
            return Request::new(Ask::Choice, "A file of that name is there. Replace it")
                .option("yes", "Yes")
                .option("no", "No")
                .default(Value::Option("no".to_string()));
        }
        let own = own_version(drafting);
        let mut request = Request::new(Ask::Choice, "DXF version").option(
            "own",
            &match own {
                Some(v) => format!("Drawing's own ({})", v.label()),
                None => "Drawing's own".to_string(),
            },
        );
        for v in DxfVersion::ALL {
            request = request.option(v.name(), v.label());
        }
        request.default(Value::Option("own".to_string()))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(source) = self.source else {
            self.source = Some(match value {
                Value::Option(id) if id == "block" => Source::Block,
                Value::Option(id) if id == "objects" => Source::Objects,
                Value::Option(id) if id == "entire" => Source::Entire,
                _ => return Err("Choose Block, Objects or Entire drawing.".to_string()),
            });
            return Ok(Step::Next);
        };
        match source {
            Source::Block if self.block.is_none() => {
                let (Value::Text(name) | Value::Option(name)) = value else {
                    return Err("Type the block's name.".to_string());
                };
                let block = block_named(&cx.drafting.tables, &name)
                    .ok_or_else(|| "The drawing has no block of that name.".to_string())?;
                if cx.drafting.tables.blocks.get(block).is_some_and(is_xref) {
                    return Err(
                        "The block is an external reference: its drawing is a file already."
                            .to_string(),
                    );
                }
                self.block = Some(block);
                return Ok(Step::Next);
            }
            Source::Objects if self.base.is_none() => {
                let Value::Point(p) = value else {
                    return Err("Give the base point.".to_string());
                };
                self.base = Some(p);
                return Ok(Step::Next);
            }
            Source::Objects if self.objects().is_none() => {
                self.handles = Some(selected(value, cx.drafting, cx.space, |_| None)?);
                return Ok(Step::Next);
            }
            Source::Objects if self.originals.is_none() => {
                self.originals = Some(match value {
                    Value::Option(id) if id == "retain" => Originals::Keep,
                    Value::Option(id) if id == "convert" => Originals::Convert,
                    Value::Option(id) if id == "delete" => Originals::Delete,
                    _ => {
                        return Err(
                            "Choose Retain, Convert to block or Delete from drawing.".to_string()
                        );
                    }
                });
                return Ok(Step::Next);
            }
            _ => {}
        }
        if self.file.is_none() {
            let Value::Text(typed) = value else {
                return Err("Type the file's name.".to_string());
            };
            let file = self.file_of(&typed)?;
            if self.originals == Some(Originals::Convert) {
                check_block_name(&cx.drafting.tables, &block_name_of(&file), None)
                    .map_err(|e| format!("The block made is named after the file: {e}"))?;
            }
            self.file = Some(file);
            return Ok(Step::Next);
        }
        if self.replace.is_none() && self.file.as_deref().is_some_and(Path::exists) {
            match value {
                Value::Option(id) if id == "yes" => self.replace = Some(true),
                Value::Option(id) if id == "no" => {
                    // Another name, then.
                    self.file = None;
                }
                _ => return Err("Choose Yes or No.".to_string()),
            }
            return Ok(Step::Next);
        }
        let chosen = match value {
            Value::Option(id) if id == "own" => None,
            Value::Option(id) => {
                Some(DxfVersion::named(&id).ok_or_else(|| "Choose a DXF version.".to_string())?)
            }
            _ => return Err("Choose a DXF version.".to_string()),
        };
        // The drawing's own version written as it is.
        let chosen = chosen.filter(|v| Some(*v) != own_version(cx.drafting));
        self.write(cx, chosen)?;
        Ok(Step::Done)
    }

    fn given_files(&mut self, files: Option<Arc<XrefFiles>>) {
        self.files = files;
    }

    fn given_objects(&mut self, handles: &[Handle]) {
        self.selection = handles.to_vec();
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}
