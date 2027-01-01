// SPDX-License-Identifier: MIT
//! Raster images and PDF underlays of 2D drafting (mitcad#5219;
//! `reference/drafting.md` "Images and PDF underlays"):
//! `drafting_attach_image` attaches an image file (PNG, JPEG, BMP, TIFF,
//! GIF) and places an image of it, `drafting_attach_pdf` a page of a PDF
//! file as an underlay (read as vectors), `drafting_clip_image` clips an
//! image or underlay (a new boundary, on, off, delete, invert),
//! `drafting_adjust_image` sets images' brightness, contrast, fade and
//! transparency and underlays' contrast, fade and monochrome,
//! `drafting_convert_pdf` replaces a PDF underlay by the lines, polylines,
//! fills and texts it shows (mitcad#8119; the query
//! `drafting_pdf_conversion` says beforehand what they are and what is left
//! out), `drafting_underlay_layer` turns a layer of an underlay's page on or
//! off, `drafting_detach_image` takes an image file or PDF page out with
//! its images or underlays, and `drafting_image_settings` sets the
//! drawing's image frame (`IMAGEFRAME`) and underlay snapping
//! (`PDFOSNAP`). Each is one undo step. The query `drafting_images` lists
//! each attached image file and PDF page with whether its file is there
//! and its images or underlays with their clip and adjustments.
//!
//! The work is the drafting crate's (`mitcad_drafting::underlay`). Paths
//! are stored relative to the design's folder (`base`, which the app
//! gives) as external references' are.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::space::Drafting;
use mitcad_model::drafting::underlay::{
    self, Adjust, ClipEdit, Converted, Placing, attachments, image_info, read_page,
};
use mitcad_model::drafting::xref::{self, XrefFiles};
use mitcad_model::kernel::Kernel;

/// A clip change as the command names it.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ClipOp {
    /// A new boundary (`points`).
    New,
    On,
    Off,
    Delete,
    Invert,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingImageCommand {
        "drafting_attach_image" => AttachImage {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// The image file; a relative path is against `base`.
            path: String,
            /// The design's folder: the path is stored relative to it.
            #[serde(default)]
            base: Option<String>,
            /// A sheet (from 0): placed in its paper space; else in the
            /// model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The image's lower left corner; left out, the origin.
            #[serde(default)]
            at: Option<[f64; 2]>,
            /// A factor of its size (its resolution and the drawing's
            /// unit give its size at 1); left out, 1.
            #[serde(default)]
            scale: Option<f64>,
            /// Radians, counter-clockwise.
            #[serde(default)]
            rotation: f64,
        },
        "drafting_attach_pdf" => AttachPdf {
            drawing: String,
            /// The PDF file; a relative path is against `base`.
            path: String,
            #[serde(default)]
            base: Option<String>,
            /// The page, from 1; left out, 1.
            #[serde(default)]
            page: Option<usize>,
            #[serde(default)]
            sheet: Option<usize>,
            #[serde(default)]
            at: Option<[f64; 2]>,
            #[serde(default)]
            scale: Option<f64>,
            #[serde(default)]
            rotation: f64,
        },
        "drafting_clip_image" => Clip {
            drawing: String,
            /// The image or PDF underlay.
            handle: Handle,
            #[serde(default)]
            sheet: Option<usize>,
            /// `new` (with `points`), `on`, `off`, `delete` or `invert`.
            op: ClipOp,
            /// A new boundary in the space: two opposite corners of a
            /// rectangle, or a polygon of three points or more.
            #[serde(default)]
            points: Vec<[f64; 2]>,
            /// The new boundary keeps what is outside it.
            #[serde(default)]
            inverted: bool,
        },
        "drafting_adjust_image" => Adjust {
            drawing: String,
            /// Images and PDF underlays; other entities are left as they
            /// are.
            handles: Vec<Handle>,
            #[serde(default)]
            sheet: Option<usize>,
            /// An image's brightness, 0 to 100.
            #[serde(default)]
            brightness: Option<u8>,
            /// An image's contrast 0 to 100, an underlay's 20 to 100.
            #[serde(default)]
            contrast: Option<u8>,
            /// An image's fade 0 to 100, an underlay's 0 to 80.
            #[serde(default)]
            fade: Option<u8>,
            /// An underlay drawn in one color.
            #[serde(default)]
            monochrome: Option<bool>,
            /// An image's background pixels left out (`transparency`).
            #[serde(default)]
            transparent: Option<bool>,
        },
        "drafting_underlay_layer" => UnderlayLayer {
            drawing: String,
            /// The PDF underlay.
            handle: Handle,
            #[serde(default)]
            sheet: Option<usize>,
            /// A layer of its page, by name (any case).
            layer: String,
            /// Shown or not.
            on: bool,
        },
        "drafting_convert_pdf" => ConvertPdf {
            drawing: String,
            /// The PDF underlay.
            handle: Handle,
            #[serde(default)]
            sheet: Option<usize>,
        },
        "drafting_detach_image" => Detach {
            drawing: String,
            /// The image file's or PDF page's name, as `drafting_images`
            /// gives it, or its definition's handle.
            image: String,
        },
        "drafting_image_settings" => Settings {
            drawing: String,
            /// `IMAGEFRAME`: 0 no frames, 1 shown and plotted, 2 shown and
            /// not plotted.
            #[serde(default)]
            image_frame: Option<u8>,
            /// `PDFOSNAP`: the object snaps find the underlays' geometry.
            #[serde(default)]
            underlay_snaps: Option<bool>,
        },
    }
}

/// The `drafting_images` query: a drawing's image files and PDF pages.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingImagesQuery {
    drawing: String,
    /// The design's folder relative paths are against; left out, each
    /// `found` is as the drawing last knew it.
    #[serde(default)]
    base: Option<String>,
}

/// The `drafting_pdf_conversion` query (mitcad#8119): what
/// `drafting_convert_pdf` would make of a PDF underlay.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingPdfConversionQuery {
    drawing: String,
    /// The PDF underlay.
    handle: Handle,
    #[serde(default)]
    sheet: Option<usize>,
}

/// The design's folder, absolute.
fn folder(base: Option<&str>) -> Option<PathBuf> {
    base.map(|b| std::path::absolute(b).unwrap_or_else(|_| PathBuf::from(b)))
}

/// A file named by a command, absolute, and its path as stored.
fn file_of(path: &str, base: Option<&str>) -> (PathBuf, String) {
    let base = folder(base);
    let file = xref::resolved(path.trim(), base.as_deref());
    let file = std::path::absolute(&file).unwrap_or(file);
    let stored = xref::stored_path(&file, base.as_deref());
    (file, stored)
}

fn read_file(file: &Path) -> Result<Vec<u8>, ApiError> {
    std::fs::read(file).map_err(|_| ApiError(format!("the file {} cannot be read", file.display())))
}

fn placing(at: Option<[f64; 2]>, scale: Option<f64>, rotation: f64) -> Placing {
    Placing {
        at: at.unwrap_or([0.0, 0.0]),
        scale: scale.unwrap_or(1.0),
        rotation,
    }
}

/// An image file's or PDF page's definition by name or handle.
fn definition_named(d: &Drafting, text: &str) -> Result<(Handle, bool, String), ApiError> {
    let text = text.trim();
    let handle = Handle::parse_hex(text);
    if let Some(def) = d
        .tables
        .image_defs
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(text) || Some(e.handle) == handle)
    {
        return Ok((def.handle, false, def.name.clone()));
    }
    if let Some(def) = d
        .tables
        .pdf_defs
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(text) || Some(e.handle) == handle)
    {
        return Ok((def.handle, true, def.name.clone()));
    }
    Err(ApiError(format!(
        "the drawing has no image or PDF page {text}"
    )))
}

/// Runs an image or PDF underlay command as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingImageCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingImageCommand::AttachImage {
            drawing,
            path,
            base,
            sheet,
            at,
            scale,
            rotation,
        } => {
            let (file, stored) = file_of(&path, base.as_deref());
            let info = image_info(&read_file(&file)?).map_err(ApiError)?;
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            changed.space_mut(sheet).map_err(ApiError)?;
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let image = underlay::attach_image(
                drafting,
                &id,
                &stored,
                &info,
                &placing(at, scale, rotation),
            )
            .map_err(ApiError)?;
            underlay::remember_found(drafting, &stored, &file);
            doc.set_drawing(uid, "Attach an image".to_owned(), changed)?;
            Ok(json!({
                "drawing": uid,
                "image": image,
                "path": stored,
                "pixels": info.pixels,
            }))
        }
        DraftingImageCommand::AttachPdf {
            drawing,
            path,
            base,
            page,
            sheet,
            at,
            scale,
            rotation,
        } => {
            let (file, stored) = file_of(&path, base.as_deref());
            let page = page.unwrap_or(1);
            let content = read_page(read_file(&file)?, page).map_err(ApiError)?;
            let notes: Vec<String> = content.left_out_note().into_iter().collect();
            let size = content.size;
            let layers: Vec<String> = content.layers.iter().map(|l| l.name.clone()).collect();
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            changed.space_mut(sheet).map_err(ApiError)?;
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let underlay = underlay::attach_pdf(
                drafting,
                &id,
                &stored,
                page,
                content,
                &placing(at, scale, rotation),
            )
            .map_err(ApiError)?;
            doc.set_drawing(uid, format!("Attach page {page} of a PDF file"), changed)?;
            Ok(json!({
                "drawing": uid,
                "underlay": underlay,
                "path": stored,
                "page": page,
                "size": size,
                "layers": layers,
                "notes": notes,
            }))
        }
        DraftingImageCommand::Clip {
            drawing,
            handle,
            sheet,
            op,
            points,
            inverted,
        } => {
            let edit = match op {
                ClipOp::New => ClipEdit::Boundary { points, inverted },
                ClipOp::On => ClipEdit::On,
                ClipOp::Off => ClipEdit::Off,
                ClipOp::Delete => ClipEdit::Delete,
                ClipOp::Invert => ClipEdit::Invert,
            };
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            underlay::clip(drafting, &id, handle, &edit).map_err(ApiError)?;
            doc.set_drawing(uid, "Clip an image".to_owned(), changed)?;
            Ok(json!({"drawing": uid, "handle": handle}))
        }
        DraftingImageCommand::Adjust {
            drawing,
            handles,
            sheet,
            brightness,
            contrast,
            fade,
            monochrome,
            transparent,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let a = Adjust {
                brightness,
                contrast,
                fade,
                monochrome,
            };
            let adjusted = underlay::adjust(drafting, &id, &handles, &a).map_err(ApiError)?;
            if let Some(on) = transparent {
                underlay::set_transparency(drafting, &id, &handles, on);
            }
            if adjusted == 0 {
                return Err(ApiError(
                    "none of the entities is an image or a PDF underlay".to_owned(),
                ));
            }
            doc.set_drawing(uid, "Adjust images".to_owned(), changed)?;
            Ok(json!({"drawing": uid, "adjusted": adjusted}))
        }
        DraftingImageCommand::UnderlayLayer {
            drawing,
            handle,
            sheet,
            layer,
            on,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            underlay::set_underlay_layer(drafting, &id, handle, &layer, on).map_err(ApiError)?;
            let label = if on {
                format!("Show the PDF layer {layer}")
            } else {
                format!("Hide the PDF layer {layer}")
            };
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({"drawing": uid, "handle": handle, "layer": layer, "on": on}))
        }
        DraftingImageCommand::ConvertPdf {
            drawing,
            handle,
            sheet,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let made = underlay::convert_pdf(drafting, &id, handle).map_err(ApiError)?;
            doc.set_drawing(uid, "Convert a PDF".to_owned(), changed)?;
            let mut answer = conversion_json(&made);
            answer["drawing"] = json!(uid);
            answer["handles"] = json!(made.handles);
            Ok(answer)
        }
        DraftingImageCommand::Detach { drawing, image } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let (def, pdf, name) = definition_named(drafting, &image)?;
            let removed = if pdf {
                underlay::detach_pdf(drafting, def)
            } else {
                underlay::detach_image(drafting, def)
            }
            .map_err(ApiError)?;
            doc.set_drawing(uid, format!("Detach {name}"), changed)?;
            Ok(json!({"drawing": uid, "definition": def, "removed": removed}))
        }
        DraftingImageCommand::Settings {
            drawing,
            image_frame,
            underlay_snaps,
        } => {
            if image_frame.is_some_and(|f| f > 2) {
                return Err(ApiError("the image frame setting is 0, 1 or 2".to_owned()));
            }
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let header = drafting.header_mut();
            if let Some(f) = image_frame {
                header.image_frame = f;
            }
            if let Some(on) = underlay_snaps {
                header.snaps.underlay_snaps = on;
            }
            let (frame, snaps) = (header.image_frame, header.snaps.underlay_snaps);
            doc.set_drawing(uid, "Change the image settings".to_owned(), changed)?;
            Ok(json!({"drawing": uid, "image_frame": frame, "underlay_snaps": snaps}))
        }
    }
}

/// What a PDF underlay is converted to: how many of each, and in `notes`
/// what is left out or stays otherwise, in sentences.
fn conversion_json(made: &Converted) -> Value {
    json!({
        "lines": made.lines,
        "polylines": made.polylines,
        "closed": made.closed,
        "fills": made.fills,
        "texts": made.texts,
        "texts_as_outlines": made.outlined,
        "left_out": {
            "images": made.images,
            "texts": made.texts_left_out,
            "shadings": made.shadings,
        },
        "truncated": made.truncated,
        "notes": made.notes(),
    })
}

/// Runs the `drafting_pdf_conversion` query (mitcad#8119): the conversion
/// made on a copy, the drawing as it is; refused in words as the command is.
pub(crate) fn pdf_conversion<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingPdfConversionQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let id = drawing.space_id(query.sheet).map_err(ApiError)?;
    let Some(drafting) = drawing.drafting.get() else {
        return Err(ApiError("the PDF underlay is not in this space".to_owned()));
    };
    let mut copy = drafting.clone();
    let made = underlay::convert_pdf(&mut copy, &id, query.handle).map_err(ApiError)?;
    let mut answer = conversion_json(&made);
    answer["drawing"] = json!(drawing.uid);
    Ok(answer)
}

/// Runs the `drafting_images` query: each image file and PDF page as
/// `mitcad_drafting::underlay::Attachment` writes it, and the drawing's
/// `image_frame` and `underlay_snaps`.
pub(crate) fn images<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingImagesQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let Some(drafting) = drawing.drafting.get() else {
        return Ok(json!({"drawing": drawing.uid, "images": []}));
    };
    let files = query.base.as_deref().map(|b| XrefFiles {
        folder: folder(Some(b)),
        ..XrefFiles::default()
    });
    let list = serde_json::to_value(attachments(drafting, files.as_ref()))
        .map_err(|e| ApiError(format!("the images could not be written: {e}")))?;
    Ok(json!({
        "drawing": drawing.uid,
        "images": list,
        "image_frame": drafting.header.image_frame,
        "underlay_snaps": drafting.header.snaps.underlay_snaps,
    }))
}

/// Finds the image files and reads the PDF pages of a drawing just read
/// from `path` (relative paths against its folder), and says in words
/// what was not found (mitcad#5219).
pub(crate) fn load_image_files(drafting: &mut Drafting, path: &Path) -> Vec<String> {
    let folder = path
        .parent()
        .map(|p| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
    let loaded = underlay::load_files(
        drafting,
        &XrefFiles {
            folder,
            ..XrefFiles::default()
        },
    );
    loaded.notes
}
