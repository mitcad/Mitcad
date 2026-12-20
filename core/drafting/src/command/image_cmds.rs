// SPDX-License-Identifier: MIT
//! Raster images and PDF underlays on the command line (mitcad#5219), in
//! the classic command lines' steps:
//!
//! - **Attach Image** (`IMAGEATTACH`, `IAT`): the image file (a path typed,
//!   relative to the design's folder), the insertion point (0,0), the scale
//!   (1: the image's size by its resolution and the drawing's unit) and the
//!   rotation (0). The images of one file share its definition.
//! - **Attach PDF** (`PDFATTACH`): the PDF file, the page (1), the insertion
//!   point, the scale and the rotation; the page is read as vectors.
//! - **Image Clip** (`IMAGECLIP`, `ICL`) and **PDF Clip** (`PDFCLIP`): an
//!   image or underlay picked, then *New boundary* (the default), *On*,
//!   *Off* or *Delete*; a new boundary *Rectangular* (the default) or
//!   *Polygonal*, *Invert Clip* switching what it keeps before it is
//!   given.
//! - **Image Adjust** (`IMAGEADJUST`): images selected, then their
//!   Brightness, Contrast and Fade (0 to 100, the first image's offered).
//! - **PDF Adjust** (`PDFADJUST`): underlays selected, then *Fade* (the
//!   default, 0 to 80), *Contrast* (20 to 100) or *Monochrome* (Yes or
//!   No) and its value.
//! - **Image Frame** (`IMAGEFRAME`): the drawing's frame setting, 0 not
//!   shown, 1 shown and plotted, 2 shown and not plotted.
//! - **Transparency** (`TRANSPARENCY`): images selected, then *On* or
//!   *Off*.
//! - **Underlay Layers** (`ULAYERS`): an underlay picked, one of its page's
//!   layers, then *On* or *Off*.
//! - **PDF Object Snap** (`PDFOSNAP`): whether the object snaps find the
//!   underlays' page geometry, 0 or 1, per drawing.
//!
//! Files are read only where the caller lets the command line read them
//! ([`crate::xref::XrefFiles`], given through [`Command::given_files`]),
//! as Attach External Reference reads them; an image or PDF is detached
//! through External References' Detach by its name. The work is
//! [`crate::underlay`]'s, so that the command line and the JSON commands
//! do the same.

use std::path::PathBuf;
use std::sync::Arc;

use mitcad_geom2d::geometry::P2;

use super::pick::picked;
use super::select::selected;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::EntityKind;
use crate::handle::Handle;
use crate::kinds::UNDERLAY_MONOCHROME;
use crate::space::{Drafting, SpaceId};
use crate::underlay::{self, Adjust, ClipEdit, Placing, image_info, read_page};
use crate::xref::XrefFiles;

/// Why a file cannot be read here.
const NO_FILES: &str =
    "Images and PDF files are read from their files, which this command line cannot open here.";

fn files_of(files: &Option<Arc<XrefFiles>>) -> Result<&XrefFiles, String> {
    files.as_deref().ok_or_else(|| NO_FILES.to_string())
}

/// The image file extensions an attached image may have.
const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "tif", "tiff", "gif"];

fn has_extension(file: &std::path::Path, extensions: &[&str]) -> bool {
    file.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

// --- Attach Image and Attach PDF --------------------------------------------------

/// The steps of an attachment: the file, a PDF's page, where it is placed.
struct AttachSteps {
    pdf: bool,
    file: Option<PathBuf>,
    page: Option<usize>,
    at: Option<P2>,
    scale: Option<f64>,
    note: Option<String>,
}

impl AttachSteps {
    fn new(pdf: bool) -> AttachSteps {
        AttachSteps {
            pdf,
            file: None,
            page: None,
            at: None,
            scale: None,
            note: None,
        }
    }

    fn request(&self) -> Request {
        if self.file.is_none() {
            return Request::new(
                Ask::Text,
                if self.pdf {
                    "PDF file to attach"
                } else {
                    "Image file to attach"
                },
            );
        }
        if self.pdf && self.page.is_none() {
            return Request::new(Ask::Number, "Page number").default(Value::Number(1.0));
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
                return Err("Type the file's path.".to_string());
            };
            let file = files.file(&typed);
            let fits = if self.pdf {
                has_extension(&file, &["pdf"])
            } else {
                has_extension(&file, IMAGE_EXTENSIONS)
            };
            if !file.is_file() || !fits {
                return Err(if self.pdf {
                    format!("“{}” is no PDF file that is there.", typed.trim())
                } else {
                    format!(
                        "“{}” is no PNG, JPEG, BMP, TIFF or GIF file that is there.",
                        typed.trim()
                    )
                });
            }
            self.file = Some(file);
            return Ok(Step::Next);
        };
        if self.pdf && self.page.is_none() {
            let Value::Number(n) = value else {
                return Err("Type the page's number.".to_string());
            };
            if !(n.is_finite() && n >= 1.0 && n.fract() == 0.0) {
                return Err("The pages are numbered from 1.".to_string());
            }
            // A page the file does not have is refused here; a file MitCad
            // cannot count the pages of is attached as asked.
            let count = std::fs::read(file)
                .ok()
                .and_then(|data| underlay::page_count(data).ok())
                .filter(|count| *count > 0);
            if let Some(count) = count
                && n as usize > count
            {
                return Err(format!(
                    "The PDF file has {count} {}: there is no page {n}.",
                    if count == 1 { "page" } else { "pages" }
                ));
            }
            self.page = Some(n as usize);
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
        let bytes = std::fs::read(&file).map_err(|_| "The file cannot be read.".to_string())?;
        let place = Placing {
            at,
            scale,
            rotation,
        };
        let stored = files.stored(&file);
        if self.pdf {
            let page = self.page.unwrap_or(1);
            let content = read_page(bytes, page)?;
            let left_out = content.left_out_note();
            underlay::attach_pdf(cx.drafting, cx.space, &stored, page, content, &place)?;
            let mut note = format!("Attached page {page} of the PDF file.");
            if let Some(more) = left_out {
                note.push(' ');
                note.push_str(&capitalized(&more));
                note.push('.');
            }
            self.note = Some(note);
        } else {
            let info = image_info(&bytes)?;
            underlay::attach_image(cx.drafting, cx.space, &stored, &info, &place)?;
            underlay::remember_found(cx.drafting, &stored, &file);
            self.note = Some(format!(
                "Attached an image of {} × {} pixels.",
                info.pixels[0], info.pixels[1]
            ));
        }
        Ok(Step::Done)
    }
}

fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Attach Image and Attach PDF.
pub struct AttachImageCommand {
    steps: AttachSteps,
    files: Option<Arc<XrefFiles>>,
}

pub fn make_attach_image() -> Box<dyn Command> {
    Box::new(AttachImageCommand {
        steps: AttachSteps::new(false),
        files: None,
    })
}

pub fn make_attach_pdf() -> Box<dyn Command> {
    Box::new(AttachImageCommand {
        steps: AttachSteps::new(true),
        files: None,
    })
}

impl Command for AttachImageCommand {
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

// --- Image Clip and PDF Clip ---------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum ClipStep {
    Pick,
    Option,
    Kind,
    FirstCorner,
    SecondCorner,
    Polygon,
}

/// Image Clip and PDF Clip.
pub struct ClipImageCommand {
    pdf: bool,
    step: ClipStep,
    target: Option<Handle>,
    inverted: bool,
    points: Vec<P2>,
}

pub fn make_image_clip() -> Box<dyn Command> {
    Box::new(ClipImageCommand::new(false))
}

pub fn make_pdf_clip() -> Box<dyn Command> {
    Box::new(ClipImageCommand::new(true))
}

impl ClipImageCommand {
    fn new(pdf: bool) -> ClipImageCommand {
        ClipImageCommand {
            pdf,
            step: ClipStep::Pick,
            target: None,
            inverted: false,
            points: Vec::new(),
        }
    }

    fn apply(&self, cx: &mut Context<'_>, edit: &ClipEdit) -> Result<Step, String> {
        let h = self
            .target
            .ok_or_else(|| "Pick the image to clip.".to_string())?;
        underlay::clip(cx.drafting, cx.space, h, edit)?;
        Ok(Step::Done)
    }

    fn boundary(&self, cx: &mut Context<'_>) -> Result<Step, String> {
        self.apply(
            cx,
            &ClipEdit::Boundary {
                points: self.points.clone(),
                inverted: self.inverted,
            },
        )
    }
}

impl Command for ClipImageCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            ClipStep::Pick => Request::new(
                Ask::Entity,
                if self.pdf {
                    "Select a PDF underlay to clip"
                } else {
                    "Select an image to clip"
                },
            ),
            ClipStep::Option => Request::new(Ask::Choice, "Clipping option")
                .option("new", "New boundary")
                .option("on", "On")
                .option("off", "Off")
                .option("delete", "Delete")
                .default(Value::Option("new".to_string())),
            ClipStep::Kind => Request::new(
                Ask::Choice,
                if self.inverted {
                    "Clipping type (outside mode)"
                } else {
                    "Clipping type (inside mode)"
                },
            )
            .option("rectangular", "Rectangular")
            .option("polygonal", "Polygonal")
            .option("invert", "Invert Clip")
            .default(Value::Option("rectangular".to_string())),
            ClipStep::FirstCorner => Request::new(Ask::Point, "First corner"),
            ClipStep::SecondCorner => {
                Request::new(Ask::Point, "Opposite corner").base(self.points.first().copied())
            }
            ClipStep::Polygon if self.points.len() < 3 => {
                Request::new(Ask::Point, "Next point").base(self.points.last().copied())
            }
            ClipStep::Polygon => Request::new(Ask::Point, "Next point, or Enter to close")
                .base(self.points.last().copied()),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match self.step {
            ClipStep::Pick => {
                let p = picked(&value, cx.drafting, cx.space)?
                    .ok_or_else(|| "Pick an image.".to_string())?;
                let kind = cx
                    .drafting
                    .space(cx.space)
                    .and_then(|s| s.get(p.handle))
                    .map(|e| &e.kind);
                let fits = match kind {
                    Some(EntityKind::Image(_)) => !self.pdf,
                    Some(EntityKind::PdfUnderlay(_)) => self.pdf,
                    _ => false,
                };
                if !fits {
                    return Err(if self.pdf {
                        "Pick a PDF underlay.".to_string()
                    } else {
                        "Pick an image.".to_string()
                    });
                }
                self.target = Some(p.handle);
                self.step = ClipStep::Option;
                Ok(Step::Next)
            }
            ClipStep::Option => {
                let id = match value {
                    Value::Option(id) => id,
                    Value::Enter => "new".to_string(),
                    _ => return Err("Choose New boundary, On, Off or Delete.".to_string()),
                };
                match id.as_str() {
                    "on" => self.apply(cx, &ClipEdit::On),
                    "off" => self.apply(cx, &ClipEdit::Off),
                    "delete" => self.apply(cx, &ClipEdit::Delete),
                    "new" => {
                        self.step = ClipStep::Kind;
                        Ok(Step::Next)
                    }
                    _ => Err("Choose New boundary, On, Off or Delete.".to_string()),
                }
            }
            ClipStep::Kind => {
                let id = match value {
                    Value::Option(id) => id,
                    Value::Enter => "rectangular".to_string(),
                    // A point given here starts a rectangle.
                    Value::Point(p) => {
                        self.points = vec![p];
                        self.step = ClipStep::SecondCorner;
                        return Ok(Step::Next);
                    }
                    _ => return Err("Choose Rectangular, Polygonal or Invert Clip.".to_string()),
                };
                match id.as_str() {
                    "rectangular" => self.step = ClipStep::FirstCorner,
                    "polygonal" => self.step = ClipStep::Polygon,
                    "invert" => self.inverted = !self.inverted,
                    _ => return Err("Choose Rectangular, Polygonal or Invert Clip.".to_string()),
                }
                Ok(Step::Next)
            }
            ClipStep::FirstCorner => {
                let Value::Point(p) = value else {
                    return Err("Give the first corner.".to_string());
                };
                self.points = vec![p];
                self.step = ClipStep::SecondCorner;
                Ok(Step::Next)
            }
            ClipStep::SecondCorner => {
                let Value::Point(p) = value else {
                    return Err("Give the opposite corner.".to_string());
                };
                self.points.push(p);
                self.boundary(cx)
            }
            ClipStep::Polygon => match value {
                Value::Point(p) => {
                    self.points.push(p);
                    Ok(Step::Next)
                }
                Value::Enter if self.points.len() >= 3 => self.boundary(cx),
                Value::Enter => {
                    Err("A polygonal boundary needs three points at least.".to_string())
                }
                _ => Err("Give the boundary's next point.".to_string()),
            },
        }
    }
}

// --- Image Adjust and PDF Adjust ---------------------------------------------------

/// The images or underlays among a selection, refused in words when there
/// are none.
fn of_kind(value: Value, cx: &Context<'_>, pdf: bool) -> Result<Vec<Handle>, String> {
    let handles = selected(value, cx.drafting, cx.space, |_| None)?;
    let store = cx
        .drafting
        .space(cx.space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    let out: Vec<Handle> = handles
        .into_iter()
        .filter(|h| {
            store.get(*h).is_some_and(|e| match &e.kind {
                EntityKind::Image(_) => !pdf,
                EntityKind::PdfUnderlay(_) => pdf,
                _ => false,
            })
        })
        .collect();
    if out.is_empty() {
        return Err(if pdf {
            "The selection has no PDF underlay.".to_string()
        } else {
            "The selection has no image.".to_string()
        });
    }
    Ok(out)
}

/// A whole number of a range typed, or why not.
fn in_range(value: &Value, low: u8, high: u8, what: &str) -> Result<u8, String> {
    let Value::Number(n) = value else {
        return Err(format!("Type the {what}, {low} to {high}."));
    };
    if !(n.is_finite() && *n >= f64::from(low) && *n <= f64::from(high)) {
        return Err(format!("The {what} is a number from {low} to {high}."));
    }
    Ok(n.round() as u8)
}

/// Image Adjust: Brightness, Contrast and Fade of the images selected.
#[derive(Default)]
pub struct ImageAdjustCommand {
    images: Vec<Handle>,
    values: Vec<u8>,
}

pub fn make_image_adjust() -> Box<dyn Command> {
    Box::<ImageAdjustCommand>::default()
}

const IMAGE_ADJUSTMENTS: [&str; 3] = ["brightness", "contrast", "fade"];

impl Command for ImageAdjustCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        if self.images.is_empty() {
            return Request::new(Ask::Selection, "Select images to adjust");
        }
        let first = self
            .images
            .first()
            .and_then(|h| drafting.space(space).and_then(|s| s.get(*h)))
            .and_then(|e| match &e.kind {
                EntityKind::Image(i) => Some([i.brightness, i.contrast, i.fade]),
                _ => None,
            })
            .unwrap_or([50, 50, 0]);
        let k = self.values.len().min(2);
        let prompt = ["Brightness", "Contrast", "Fade"][k];
        Request::new(Ask::Number, prompt).default(Value::Number(f64::from(first[k])))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.images.is_empty() {
            self.images = of_kind(value, cx, false)?;
            return Ok(Step::Next);
        }
        let k = self.values.len().min(2);
        self.values
            .push(in_range(&value, 0, 100, IMAGE_ADJUSTMENTS[k])?);
        if self.values.len() < 3 {
            return Ok(Step::Next);
        }
        let a = Adjust {
            brightness: Some(self.values[0]),
            contrast: Some(self.values[1]),
            fade: Some(self.values[2]),
            monochrome: None,
        };
        underlay::adjust(cx.drafting, cx.space, &self.images, &a)?;
        Ok(Step::Done)
    }
}

/// PDF Adjust: Fade, Contrast or Monochrome of the underlays selected.
#[derive(Default)]
pub struct PdfAdjustCommand {
    underlays: Vec<Handle>,
    option: Option<String>,
}

pub fn make_pdf_adjust() -> Box<dyn Command> {
    Box::<PdfAdjustCommand>::default()
}

impl Command for PdfAdjustCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        if self.underlays.is_empty() {
            return Request::new(Ask::Selection, "Select PDF underlays to adjust");
        }
        let first = self
            .underlays
            .first()
            .and_then(|h| drafting.space(space).and_then(|s| s.get(*h)))
            .and_then(|e| match &e.kind {
                EntityKind::PdfUnderlay(u) => Some((**u).clone()),
                _ => None,
            });
        match self.option.as_deref() {
            None => Request::new(Ask::Choice, "PDF underlay option")
                .option("fade", "Fade")
                .option("contrast", "Contrast")
                .option("monochrome", "Monochrome")
                .default(Value::Option("fade".to_string())),
            Some("fade") => Request::new(Ask::Number, "Fade")
                .default(Value::Number(f64::from(first.map_or(0, |u| u.fade)))),
            Some("contrast") => Request::new(Ask::Number, "Contrast")
                .default(Value::Number(f64::from(first.map_or(100, |u| u.contrast)))),
            Some(_) => {
                let on = first.is_some_and(|u| u.flags & UNDERLAY_MONOCHROME != 0);
                Request::new(Ask::Choice, "Monochrome")
                    .option("yes", "Yes")
                    .option("no", "No")
                    .default(Value::Option(if on { "yes" } else { "no" }.to_string()))
            }
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.underlays.is_empty() {
            self.underlays = of_kind(value, cx, true)?;
            return Ok(Step::Next);
        }
        let Some(option) = self.option.clone() else {
            let id = match value {
                Value::Option(id) => id,
                Value::Enter => "fade".to_string(),
                _ => return Err("Choose Fade, Contrast or Monochrome.".to_string()),
            };
            if !matches!(id.as_str(), "fade" | "contrast" | "monochrome") {
                return Err("Choose Fade, Contrast or Monochrome.".to_string());
            }
            self.option = Some(id);
            return Ok(Step::Next);
        };
        let mut a = Adjust::default();
        match option.as_str() {
            "fade" => a.fade = Some(in_range(&value, 0, 80, "fade")?),
            "contrast" => a.contrast = Some(in_range(&value, 20, 100, "contrast")?),
            _ => {
                let Value::Option(id) = value else {
                    return Err("Choose Yes or No.".to_string());
                };
                a.monochrome = Some(id == "yes");
            }
        }
        underlay::adjust(cx.drafting, cx.space, &self.underlays, &a)?;
        Ok(Step::Done)
    }
}

// --- Image Frame, Transparency and PDF Object Snap ---------------------------------

/// Image Frame: the drawing's `IMAGEFRAME`.
#[derive(Default)]
pub struct ImageFrameCommand;

pub fn make_image_frame() -> Box<dyn Command> {
    Box::new(ImageFrameCommand)
}

impl Command for ImageFrameCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(
            Ask::Number,
            "Image frame (0 not shown, 1 shown and plotted, 2 shown and not plotted)",
        )
        .default(Value::Number(f64::from(drafting.header.image_frame)))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let frame = in_range(&value, 0, 2, "image frame setting")?;
        cx.drafting.header_mut().image_frame = frame;
        Ok(Step::Done)
    }
}

/// Transparency: an image's background pixels shown or not.
#[derive(Default)]
pub struct TransparencyCommand {
    images: Vec<Handle>,
}

pub fn make_transparency() -> Box<dyn Command> {
    Box::<TransparencyCommand>::default()
}

impl Command for TransparencyCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        if self.images.is_empty() {
            return Request::new(Ask::Selection, "Select images");
        }
        let on = self
            .images
            .first()
            .and_then(|h| drafting.space(space).and_then(|s| s.get(*h)))
            .is_some_and(|e| matches!(&e.kind, EntityKind::Image(i) if i.display & 8 != 0));
        Request::new(Ask::Choice, "Transparency mode")
            .option("on", "On")
            .option("off", "Off")
            .default(Value::Option(if on { "on" } else { "off" }.to_string()))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.images.is_empty() {
            self.images = of_kind(value, cx, false)?;
            return Ok(Step::Next);
        }
        let Value::Option(id) = value else {
            return Err("Choose On or Off.".to_string());
        };
        underlay::set_transparency(cx.drafting, cx.space, &self.images, id == "on");
        Ok(Step::Done)
    }
}

/// PDF Object Snap: `PDFOSNAP`, per drawing.
#[derive(Default)]
pub struct PdfOsnapCommand;

pub fn make_pdf_osnap() -> Box<dyn Command> {
    Box::new(PdfOsnapCommand)
}

impl Command for PdfOsnapCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(
            Ask::Number,
            "Snap to the PDF underlays' geometry (0 off, 1 on)",
        )
        .default(Value::Number(if drafting.header.snaps.underlay_snaps {
            1.0
        } else {
            0.0
        }))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let on = in_range(&value, 0, 1, "snap setting")?;
        cx.drafting.header_mut().snaps.underlay_snaps = on == 1;
        Ok(Step::Done)
    }
}

// --- Underlay Layers -----------------------------------------------------------------

/// Underlay Layers: a layer of a PDF underlay's page turned on or off.
#[derive(Default)]
pub struct UnderlayLayersCommand {
    underlay: Option<Handle>,
    layer: Option<String>,
}

pub fn make_underlay_layers() -> Box<dyn Command> {
    Box::<UnderlayLayersCommand>::default()
}

/// The page layers of an underlay with whether it shows each.
fn page_layers(d: &Drafting, space: &SpaceId, h: Handle) -> Vec<(String, bool)> {
    let Some(EntityKind::PdfUnderlay(u)) = d.space(space).and_then(|s| s.get(h)).map(|e| &e.kind)
    else {
        return Vec::new();
    };
    let Some(def) = d.tables.pdf_defs.get(u.definition) else {
        return Vec::new();
    };
    def.content
        .layers
        .iter()
        .enumerate()
        .map(|(i, l)| {
            (
                l.name.clone(),
                def.content.shows(Some(i as u32), &u.layers_off),
            )
        })
        .collect()
}

impl Command for UnderlayLayersCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        let Some(h) = self.underlay else {
            return Request::new(Ask::Entity, "Select a PDF underlay");
        };
        let layers = page_layers(drafting, space, h);
        let Some(layer) = &self.layer else {
            let mut r = Request::new(Ask::Choice, "Layer of the PDF page");
            for (name, _) in &layers {
                r = r.option(name, name);
            }
            return r;
        };
        let on = layers
            .iter()
            .find(|(n, _)| n == layer)
            .is_some_and(|(_, on)| *on);
        Request::new(Ask::Choice, "Layer shown")
            .option("on", "On")
            .option("off", "Off")
            .default(Value::Option(if on { "off" } else { "on" }.to_string()))
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(h) = self.underlay else {
            let p = picked(&value, cx.drafting, cx.space)?
                .ok_or_else(|| "Pick a PDF underlay.".to_string())?;
            let is_underlay = cx
                .drafting
                .space(cx.space)
                .and_then(|s| s.get(p.handle))
                .is_some_and(|e| matches!(e.kind, EntityKind::PdfUnderlay(_)));
            if !is_underlay {
                return Err("Pick a PDF underlay.".to_string());
            }
            if page_layers(cx.drafting, cx.space, p.handle).is_empty() {
                return Err("The underlay's PDF page has no layers.".to_string());
            }
            self.underlay = Some(p.handle);
            return Ok(Step::Next);
        };
        let Some(layer) = self.layer.clone() else {
            let name = match value {
                Value::Option(n) | Value::Text(n) => n,
                _ => return Err("Choose one of the page's layers.".to_string()),
            };
            let layers = page_layers(cx.drafting, cx.space, h);
            let Some((found, _)) = layers
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(name.trim()))
            else {
                return Err(format!("The PDF page has no layer “{}”.", name.trim()));
            };
            self.layer = Some(found.clone());
            return Ok(Step::Next);
        };
        let Value::Option(id) = value else {
            return Err("Choose On or Off.".to_string());
        };
        underlay::set_underlay_layer(cx.drafting, cx.space, h, &layer, id == "on")?;
        Ok(Step::Done)
    }
}

/// Detaches an image file's or a PDF page's definition named so, for
/// External References' Detach: Some(note) when the name is one, None
/// when the drawing has no image or PDF of the name.
pub(super) fn detach_named(d: &mut Drafting, name: &str) -> Option<Result<String, String>> {
    let name = name.trim();
    let image = d
        .tables
        .image_defs
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(name))
        .map(|e| (e.handle, e.name.clone()));
    if let Some((h, name)) = image {
        return Some(
            underlay::detach_image(d, h)
                .map(|n| format!("Detached the image {name} and its {}.", count(n, "image"))),
        );
    }
    let pdf = d
        .tables
        .pdf_defs
        .iter()
        .find(|e| e.name.eq_ignore_ascii_case(name))
        .map(|e| (e.handle, e.name.clone()));
    let (h, name) = pdf?;
    Some(
        underlay::detach_pdf(d, h)
            .map(|n| format!("Detached the PDF {name} and its {}.", count(n, "underlay"))),
    )
}

fn count(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}
