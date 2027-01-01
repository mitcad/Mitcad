// SPDX-License-Identifier: MIT
//! A DXF file's 2D content as a drawing (mitcad#4736; `reference/drafting.md` "2D
//! drafting", "A DXF file opened as a drawing"): the command
//! `drafting_import_dxf` reads an ASCII DXF file with
//! `mitcad_drafting::dxf::read_file` into a new drawing of the design, its
//! model space holding the file's, each layout a sheet with its paper
//! space and model space viewports (mitcad#4748; one sheet when the file
//! has no layout); one undo step. Opening a `.dxf` makes a new design with
//! it. `drafting_export_dxf` (mitcad#4748) writes a drawing, or one of its
//! blocks, as a DXF file: its sheets as layouts, and no other layout of
//! the file it was read from, in the sheets' order (mitcad#5105). A
//! layout's paper is its sheet's size both ways (mitcad#5032). Its
//! `version` (mitcad#5131) writes it in R2000 to R2018, in that version's
//! form: what the version has no form for is written in one it has or
//! left out, and the notes say so. A file's external references are
//! loaded from their files when it is read (mitcad#5192): the answer's
//! `xrefs` counts them, and a warning says in words how many were not
//! found. Write Block (mitcad#5223): a block, objects of a space
//! (`handles` with `sheet` and `base`) or the model space alone (`space`)
//! written as a drawing of its own with only what its entities use.

use std::borrow::Cow;
use std::path::Path;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drafting_images::load_image_files;
use super::drawings::DrawingsOps as _;
// Recover (mitcad#5229).
use super::drafting_purge::audit_json;
use mitcad_model::Document;
use mitcad_model::drafting::dxf::constraints::{export_notes, not_carried};
use mitcad_model::drafting::dxf::{
    DxfVersion, LayoutOut, LayoutPaper, LayoutRead, LeftOut, PaperOut, ViewportOut, WblockPaths,
    WblockSource, WriteOptions, in_version, layout_object, layout_paper, read_file,
    regions_left_out, untwisted, viewport_ucs, viewport_window, write_bytes, write_wblock,
    written_version,
};
use mitcad_model::drafting::entity::{Circle, Common, EntityKind, Lineweight, Text};
use mitcad_model::drafting::handle::Handle;
use mitcad_model::drafting::named_views::ViewWindow;
use mitcad_model::drafting::recover::{self, Recovery};
use mitcad_model::drafting::rect::Rect;
use mitcad_model::drafting::space::{Drafting, SpaceId};
use mitcad_model::drafting::turn::Turn;
use mitcad_model::drafting::ucs::UcsSet;
use mitcad_model::drafting::xref::load_opened_files;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::compose::{DetailMark, detail_circle};
use mitcad_model_drawing::def::{
    Drawing, DrawingDefaults, DrawingSheet, DrawingUid, DrawingView, StandardView, Subject,
    ViewDirection, ViewFrame, ViewKind,
};
use mitcad_model_drawing::drafting_def::DrawingDrafting;
use mitcad_model_drawing::sheet::{Anchor, Group, Item, LineWidths};
use mitcad_model_drawing::{Orientation, SheetSize};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingDxfCommand {
        "drafting_import_dxf" => Import {
            /// The ASCII DXF file.
            path: String,
            /// The new drawing's name; the file's name without its
            /// extension when left out (the next free `DrawingN` when a
            /// drawing has that name).
            #[serde(default)]
            name: Option<String>,
            /// A sheet with no model space viewport and an empty paper
            /// space gets one showing the whole model space, fitted to
            /// the sheet (mitcad-cli's PDF of a file, mitcad#4751).
            #[serde(default)]
            fit_model: bool,
            /// Recover (mitcad#5229): a damaged file read as far as it
            /// can be, its groups mended, then audited with its defects
            /// fixed; the answer's `recovered` says what was mended.
            #[serde(default)]
            recover: bool,
        },
        "drafting_export_dxf" => Export {
            /// The drawing (`D1`, or its name).
            drawing: String,
            /// The DXF file written.
            path: String,
            /// One of its blocks written as a drawing of its own (write
            /// block), by name; the whole drawing when left out.
            #[serde(default)]
            block: Option<String>,
            /// The DXF version written (mitcad#5131): `r2000`, `r2004`,
            /// `r2007`, `r2010`, `r2013` or `r2018`; the drawing's own
            /// when left out.
            #[serde(default)]
            version: Option<String>,
            /// Entities of a space written as a drawing of its own (Write
            /// Block's objects, mitcad#5223), in their draw order.
            #[serde(default)]
            handles: Option<Vec<Handle>>,
            /// With `handles`: a sheet (from 0), its paper space's
            /// entities; else the model space's.
            #[serde(default)]
            sheet: Option<usize>,
            /// With `handles`: the point that becomes the new drawing's
            /// origin; `[0, 0]` when left out.
            #[serde(default)]
            base: Option<[f64; 2]>,
            /// `model`: the model space alone as a drawing of its own
            /// (Write Block's entire drawing, mitcad#5223).
            #[serde(default)]
            space: Option<String>,
            /// The design's folder, which the drawing's relative external
            /// reference paths are against: with it, a block, objects or
            /// the model space write those paths relative to the new
            /// file's folder (mitcad#5223).
            #[serde(default)]
            folder: Option<String>,
            /// What the Model tab shows (mitcad#5226), two opposite corners
            /// in the model space: written as the file's active view.
            #[serde(default)]
            active_view: Option<[[f64; 2]; 2]>,
        },
    }
}

/// Runs `drafting_import_dxf`.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingDxfCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingDxfCommand::Import {
            path,
            name,
            fit_model,
            recover,
        } => import(doc, &path, name, fit_model, recover),
        DraftingDxfCommand::Export {
            drawing,
            path,
            block,
            version,
            handles,
            sheet,
            base,
            space,
            folder,
            active_view,
        } => {
            let part = Part {
                block,
                handles,
                sheet,
                base,
                space,
                folder,
            };
            let active = active_view.and_then(|[a, b]| ViewWindow::of_corners(a, b));
            export(doc, &drawing, &path, part, version.as_deref(), active)
        }
    }
}

/// What of a drawing `drafting_export_dxf` writes as a drawing of its own
/// (Write Block, mitcad#5223); all left out: the whole drawing.
struct Part {
    block: Option<String>,
    handles: Option<Vec<Handle>>,
    sheet: Option<usize>,
    base: Option<[f64; 2]>,
    space: Option<String>,
    folder: Option<String>,
}

impl Part {
    /// The whole drawing, its layouts with it.
    fn is_whole(&self) -> bool {
        self.block.is_none() && self.handles.is_none() && self.space.is_none()
    }

    /// The Write Block source, if one is asked for, with its paths: those
    /// of the design and the new file's folder.
    fn source(
        &self,
        drawing: &Drawing,
        d: &Drafting,
        path: &str,
    ) -> Result<Option<(WblockSource, WblockPaths)>, ApiError> {
        let given = [
            self.block.is_some(),
            self.handles.is_some(),
            self.space.is_some(),
        ];
        if given.iter().filter(|g| **g).count() > 1 {
            return Err(ApiError(
                "give one of block, handles and space, not more".to_owned(),
            ));
        }
        if self.handles.is_none() && (self.sheet.is_some() || self.base.is_some()) {
            return Err(ApiError("sheet and base go with handles".to_owned()));
        }
        let source = if let Some(name) = &self.block {
            let found = d
                .tables
                .blocks
                .by_name(name)
                .ok_or_else(|| ApiError("the drawing has no block of that name".to_owned()))?;
            WblockSource::Block(found.handle)
        } else if let Some(handles) = &self.handles {
            WblockSource::Objects {
                space: drawing.space_id(self.sheet).map_err(ApiError)?,
                handles: handles.clone(),
                base: self.base.unwrap_or([0.0, 0.0]),
            }
        } else if let Some(space) = &self.space {
            if !space.eq_ignore_ascii_case("model") {
                return Err(ApiError(format!(
                    "unknown space “{space}” (expected model)"
                )));
            }
            WblockSource::Entire
        } else {
            return Ok(None);
        };
        let absolute = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let paths = WblockPaths {
            design: self.folder.as_deref().map(|f| absolute(Path::new(f))),
            folder: self
                .folder
                .as_ref()
                .and_then(|_| absolute(Path::new(path)).parent().map(Path::to_path_buf)),
        };
        Ok(Some((source, paths)))
    }
}

fn import<K: Kernel>(
    doc: &mut Document<K>,
    path: &str,
    name: Option<String>,
    fit_model: bool,
    recover: bool,
) -> Result<Value, ApiError> {
    let (read, recovery) = if recover {
        let (read, recovery) = recover::dxf_file(path).map_err(ApiError)?;
        (read, Some(recovery))
    } else {
        (read_file(path).map_err(ApiError)?, None)
    };
    let name = match name {
        Some(name) => name,
        None => {
            let stem = Path::new(path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .trim()
                .to_owned();
            // A name a drawing has already: the next free one instead.
            if doc.find_drawing(&stem).is_ok() {
                String::new()
            } else {
                stem
            }
        }
    };
    let defects: Vec<Value> = read
        .defects
        .iter()
        .map(|d| json!({"line": d.line, "type": d.kind, "reason": d.reason}))
        .collect();
    let entities = read.read_count();
    let refused = read.refused_count();
    let mut drafting = read.drafting;
    // Each external reference's drawing loaded from its file, a relative
    // path against the file's folder (mitcad#5192).
    let xrefs = load_opened_files(&mut drafting, Path::new(path));
    // The regions whose body MitCad cannot read (mitcad#5317): counted in
    // words, their handles in `unread_regions`.
    let unread_regions = unread_regions_json(&read.unread_regions);
    let unread_note = mitcad_model::drafting::dxf::unread_regions_note(read.unread_regions.len());
    let mut warnings = read.warnings;
    warnings.extend(unread_note);
    warnings.extend(xrefs.notes(false));
    // The images' and PDF underlays' files found as the references' are
    // (mitcad#5219): a missing one counted in a note.
    warnings.extend(load_image_files(&mut drafting, Path::new(path)));
    let mut sheets = sheets_of(&mut drafting, &read.layouts);
    if fit_model {
        fit_model_views(&drafting, &mut sheets);
    }
    let drawing = Drawing {
        uid: DrawingUid(0),
        name,
        component: ComponentUid::ROOT,
        sheets: sheets.into_iter().map(Into::into).collect(),
        revisions: Vec::new(),
        exported: 0,
        defaults: DrawingDefaults::default(),
        cut_sheet: None,
        instructions: None,
        drafting: DrawingDrafting::of(drafting),
    };
    let uid = doc.add_drawing(drawing)?;
    let added = doc.find_drawing(&uid.to_string())?;
    let mut answer = json!({
        "drawing": uid,
        "name": added.name,
        "units": added.drafting.units(),
        "entities": entities,
        "read": read.read,
        "not_read": read.not_read,
        "refused": refused,
        "defects": defects,
        "warnings": warnings,
        "unread_regions": unread_regions,
        "xrefs": xrefs,
        "handle_clashes": read.handle_clashes,
        "sheets": added.sheets.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
    });
    if let Some(recovery) = &recovery {
        answer["recovered"] = recovered_json(&uid, recovery);
    }
    Ok(answer)
}

/// The regions whose body MitCad cannot read (mitcad#5317) as an import
/// answer's `unread_regions`: their count, the note a person reads (none
/// for no region) and their handles in the drawing, for agents and the log.
pub(crate) fn unread_regions_json(handles: &[mitcad_model::drafting::handle::Handle]) -> Value {
    json!({
        "count": handles.len(),
        "note": mitcad_model::drafting::dxf::unread_regions_note(handles.len()),
        "handles": handles,
    })
}

/// What Recover mended (mitcad#5229) as the answer's `recovered`: the
/// entities read, the repairs by kind with their counts and words, the
/// summary a person reads, where each fault was (`details`, for agents and
/// the log) and Audit's findings as `drafting_audit` gives them.
pub(crate) fn recovered_json(uid: &DrawingUid, recovery: &Recovery) -> Value {
    let mut out = recovery.json();
    out["audit"] = audit_json(uid, &recovery.audited);
    out
}

/// The sheets of a file's layouts, in tab order, each with its paper space
/// and a model space viewport for each of its plain `VIEWPORT`s (their own
/// UCSs set in the header), those turned by quarter turns made plain, their
/// view turned (mitcad#6837); one sheet when the file has no layout.
pub(crate) fn sheets_of(drafting: &mut Drafting, layouts: &[LayoutRead]) -> Vec<DrawingSheet> {
    let mm = drafting.mm_per_unit(&SpaceId::Model);
    let mut sheets = Vec::with_capacity(layouts.len().max(1));
    let mut next_view = 1u32;
    let mut own_ucs: Vec<(u32, UcsSet)> = Vec::new();
    for layout in layouts {
        let mut sheet = DrawingSheet::new(layout.name.clone());
        sheet.paper = Some(layout.key.clone());
        (sheet.size, sheet.orientation) = sheet_size_of(layout.paper);
        let turns = untwist_viewports(drafting, &layout.key);
        if let Some(paper) = drafting.papers.get(&layout.key) {
            for e in paper.iter() {
                let EntityKind::Viewport(vp) = &e.kind else {
                    continue;
                };
                let Some((shown, scale)) = viewport_window(vp, mm) else {
                    continue;
                };
                // A turned one's window is as wide as its frame is high.
                let turn = turns
                    .iter()
                    .find(|(h, _)| *h == e.handle)
                    .map_or(Turn::NONE, |(_, turn)| *turn);
                let [w, h] = turn.size([shown.width(), shown.height()]);
                let window = if turn.swaps_sides() {
                    let c = shown.center();
                    Rect::new(
                        [c[0] - w / 2.0, c[1] - h / 2.0],
                        [c[0] + w / 2.0, c[1] + h / 2.0],
                    )
                } else {
                    shown
                };
                let id = next_view;
                next_view += 1;
                if let Some(set) = viewport_ucs(vp, &drafting.tables) {
                    own_ucs.push((id, set));
                }
                let frozen: Vec<Handle> = vp
                    .frozen_layers
                    .iter()
                    .copied()
                    .filter(|h| !h.is_none())
                    .collect();
                let mut view = model_space_view(id, vp.center, window, scale, frozen);
                view.rotation = turn.degrees();
                sheet.views.push(view);
            }
        }
        sheets.push(sheet);
    }
    if !own_ucs.is_empty() {
        let header = Arc::make_mut(&mut drafting.header);
        for (id, set) in own_ucs {
            header.ucs.viewports.entry(id).or_default().current = set;
        }
    }
    if sheets.is_empty() {
        sheets.push(DrawingSheet::new("Sheet1"));
    }
    sheets
}

/// Makes a layout's viewports turned by quarter turns plain ones, as the
/// frames of MitCad's turned views are (mitcad#6837); which, and the turn
/// of each, above -180 and up to 180 degrees. The DXF writer turns them
/// again.
fn untwist_viewports(drafting: &mut Drafting, key: &str) -> Vec<(Handle, Turn)> {
    let turned: Vec<_> = drafting
        .papers
        .get(key)
        .into_iter()
        .flat_map(|paper| paper.iter())
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(vp) => untwisted(vp).map(|(plain, turn)| (e.handle, plain, turn)),
            _ => None,
        })
        .collect();
    let mut turns = Vec::with_capacity(turned.len());
    if turned.is_empty() {
        return turns;
    }
    let Some(paper) = drafting.papers.get_mut(key) else {
        return turns;
    };
    for (handle, plain, turn) in turned {
        paper.modify(handle, |e| {
            if let EntityKind::Viewport(vp) = &mut e.kind {
                **vp = plain;
            }
        });
        let degrees = turn.degrees().rem_euclid(360.0);
        let degrees = if degrees > 180.0 {
            degrees - 360.0
        } else {
            degrees
        };
        turns.push((handle, Turn::of(degrees)));
    }
    turns
}

/// The part of a sheet a fitted model space viewport takes.
const FIT_SHARE: f64 = 0.85;

/// A model space viewport showing the whole model space, in the middle of
/// each sheet that has none and whose paper space is empty: what a plot of
/// a file drawn only in its model space shows (mitcad#4751).
pub(crate) fn fit_model_views(drafting: &Drafting, sheets: &mut [DrawingSheet]) {
    let Some(bounds) = drafting.model.bounds().filter(Rect::is_finite) else {
        return;
    };
    let mm = drafting.mm_per_unit(&SpaceId::Model);
    if !(mm.is_finite() && mm > 0.0) {
        return;
    }
    // A margin of a hundredth of the longer side, so that nothing on the
    // edge is clipped (a unit around a single point).
    let margin = if bounds.size() > 0.0 {
        bounds.size() / 100.0
    } else {
        1.0
    };
    let window = bounds.inflate(margin);
    let mut next_view = sheets
        .iter()
        .flat_map(|s| s.views.iter().map(|v| v.id))
        .max()
        .unwrap_or(0)
        + 1;
    for sheet in sheets.iter_mut() {
        let has_viewport = sheet.views.iter().any(|v| {
            v.subject
                .as_ref()
                .is_some_and(|s| s.model_space().is_some())
        });
        let paper_drawn = sheet
            .paper
            .as_ref()
            .and_then(|key| drafting.papers.get(key))
            .is_some_and(|paper| !paper.is_empty());
        if has_viewport || paper_drawn {
            continue;
        }
        let (width, height) = sheet.dimensions();
        let scale =
            FIT_SHARE * (width / (window.width() * mm)).min(height / (window.height() * mm));
        if !(scale.is_finite() && scale > 0.0) {
            continue;
        }
        sheet.views.push(model_space_view(
            next_view,
            [width / 2.0, height / 2.0],
            window,
            scale,
            Vec::new(),
        ));
        next_view += 1;
    }
}

/// A model space viewport as a sheet's base view (mitcad#4734).
pub(crate) fn model_space_view(
    id: u32,
    place: [f64; 2],
    window: Rect,
    scale: f64,
    frozen_layers: Vec<Handle>,
) -> DrawingView {
    DrawingView {
        id,
        kind: ViewKind::Base {
            direction: ViewDirection::Named(StandardView::Front),
        },
        place,
        scale: None,
        scale_notation: None,
        style: None,
        label: None,
        label_offset: None,
        letter_offsets: [[0.0; 2]; 2],
        arrow_offsets: [0.0; 2],
        // A file's frame is shown, on its layer as written (mitcad#5813).
        subject: Some(Subject::ModelSpace {
            window,
            scale,
            frozen_layers,
            hide_frame: false,
        }),
        breaks: Vec::new(),
        local_sections: Vec::new(),
        aligned: true,
        center_marks: false,
        retrieved_dimensions: false,
        model_annotations: false,
        annotations: Vec::new(),
        rotation: 0.0,
        sketch: Vec::new(),
        lines: Vec::new(),
        body_edges: Vec::new(),
        sketches: Vec::new(),
        hidden_marks: Vec::new(),
        hidden_placements: Vec::new(),
        show_zone: false,
        given_direction: None,
        explode: None,
        explode_step_id: None,
        hidden: false,
        scope: None,
        frame: ViewFrame::default(),
        isometric_hidden_lines: false,
        inherit_breaks: false,
        thread_symbols: true,
        // Given by the document (mitcad#6105).
        model_space_number: None,
        sheet_scale: false,
    }
}

/// How near a layout's paper is to a standard size's sides to be that
/// size, mm.
const STANDARD_PAPER_TOLERANCE: f64 = 0.5;

/// The size and orientation of a sheet of a layout's paper (mitcad#5032):
/// a standard size where its sides are one's (within half a millimeter),
/// landscape or portrait as it lies; else a size of its own; the default
/// where the layout gives none, or one no sheet has (each side 10 to
/// 10 000 mm).
fn sheet_size_of(paper: Option<LayoutPaper>) -> (SheetSize, Orientation) {
    let fallback = (SheetSize::default(), Orientation::default());
    let Some(paper) = paper else {
        return fallback;
    };
    let long = paper.width.max(paper.height);
    let short = paper.width.min(paper.height);
    let standard = SheetSize::ALL.into_iter().find(|size| {
        let (l, s) = size.landscape();
        (l - long).abs() <= STANDARD_PAPER_TOLERANCE
            && (s - short).abs() <= STANDARD_PAPER_TOLERANCE
    });
    if let Some(size) = standard {
        let orientation = if paper.height > paper.width {
            Orientation::Portrait
        } else {
            Orientation::Landscape
        };
        return (size, orientation);
    }
    SheetSize::custom(paper.width, paper.height)
        .map_or(fallback, |size| (size, Orientation::default()))
}

/// A sheet's size as its layout's paper (mitcad#5032); None for a layout
/// of the file whose paper gives the sheet the size it has: the sheet's
/// size was not changed, and the layout keeps its own plot settings.
fn paper_out(d: &Drafting, key: &str, sheet: &DrawingSheet) -> Option<PaperOut> {
    let (width, height) = sheet.dimensions();
    if let Some(layout) = layout_object(d, key) {
        let (size, orientation) = sheet_size_of(layout_paper(d, layout));
        let (w, h) = size.oriented(orientation);
        if (w - width).abs() <= 1e-6 && (h - height).abs() <= 1e-6 {
            return None;
        }
    }
    let standard = if sheet.size.is_custom() {
        String::new()
    } else {
        sheet.size.key().to_owned()
    };
    Some(PaperOut {
        width,
        height,
        inches: standard.starts_with("ANSI_"),
        standard,
    })
}

/// The key a sheet without a paper space is written under: no paper
/// space's key has a space in it.
fn sheet_key(si: usize) -> String {
    format!("sheet {}", si + 1)
}

/// A drawing's sheets as the layouts written: each its paper space, its
/// name, and its model space viewports (with their own UCSs); all of them,
/// in the sheets' order (mitcad#5105): a layout of the file whose sheet was
/// deleted is left out, and the tab orders follow a sheet moved.
fn write_options(drawing: &Drawing, d: &Drafting) -> WriteOptions {
    let mm = d.mm_per_unit(&SpaceId::Model);
    // A frame hidden on the sheet goes on Defpoints (mitcad#5813,
    // [`with_defpoints`] adds it when the drawing has none).
    let defpoints = d.tables.layers.by_name(DEFPOINTS).map(|l| l.handle);
    let layouts = drawing
        .sheets
        .iter()
        .enumerate()
        .map(|(si, sheet)| {
            let viewports = sheet
                .views
                .iter()
                .filter(|v| !v.hidden)
                .filter_map(|v| {
                    // A model space view, or a detail of one cut to its
                    // circle (mitcad#6960).
                    let seen = drawing.model_space_shown(si, v.id)?;
                    let round = seen.radius.is_some();
                    let ucs = d
                        .header
                        .ucs
                        .viewports
                        .get(&v.id)
                        .map(|p| p.current.clone())
                        .filter(|s| *s != UcsSet::default());
                    let look = seen.look;
                    // Turned as the view is (mitcad#6837), a detail as the
                    // view it is made from.
                    let mut out = ViewportOut::of_window(
                        look.place,
                        &look.window,
                        look.scale,
                        mm,
                        seen.frozen_layers,
                        ucs,
                    )
                    .turned(look.turn);
                    out.round = round;
                    // A detail has no frame on its sheet.
                    if round || v.subject.as_ref().is_some_and(Subject::frame_hidden) {
                        out.layer = defpoints;
                    }
                    Some(out)
                })
                .collect();
            let key = sheet.paper.clone().unwrap_or_else(|| sheet_key(si));
            LayoutOut {
                paper: paper_out(d, &key, sheet),
                key,
                name: sheet.name.clone(),
                viewports: Some(viewports),
            }
        })
        .collect();
    WriteOptions {
        layouts,
        complete: true,
        version: None,
    }
}

/// The layer that is never plotted, which a hidden frame is written on.
const DEFPOINTS: &str = "Defpoints";

/// The drawing written when a model space view's frame is hidden
/// (mitcad#5813), as a detail's is (mitcad#6960), and its drafting has no `Defpoints` layer: a copy with
/// one (not plotted); None when it needs none. The drawing itself does not
/// change.
fn with_defpoints(drawing: &Drawing) -> Result<Option<Drawing>, ApiError> {
    let Some(d) = drawing.drafting.get() else {
        return Ok(None);
    };
    let hides = drawing.sheets.iter().any(|sheet| {
        sheet.views.iter().any(|v| {
            !v.hidden
                && (v.subject.as_ref().is_some_and(Subject::frame_hidden)
                    || sheet.is_model_space_detail(v.id))
        })
    });
    if !hides || d.tables.layers.by_name(DEFPOINTS).is_some() {
        return Ok(None);
    }
    let mut copy = drawing.clone();
    let drafting = copy.drafting_for_commands().map_err(ApiError)?;
    let mut seed = drafting.seed;
    let tables = drafting.tables_mut();
    let handle = tables.add_layer(&mut seed, DEFPOINTS).map_err(ApiError)?;
    if let Some(layer) = tables.layers.get_mut(handle) {
        layer.plot = false;
    }
    drafting.seed = seed;
    Ok(Some(copy))
}

/// The drawing written when a sheet shows details of its model space views
/// (mitcad#6960): a copy with each one's circle and letter on its parent
/// and its label under it, as the sheet draws them, in the sheets' paper
/// spaces, where a layout has them; None when there is no such detail. The
/// drawing itself does not change.
fn with_detail_marks<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
) -> Result<Option<Drawing>, ApiError> {
    let mut copy: Option<Drawing> = None;
    for (si, sheet) in drawing.sheets.iter().enumerate() {
        // Its own, and those on other sheets of its views (mitcad#6961),
        // whose circle it draws, their sheet named beside the letter.
        let own = sheet.views.iter().map(|v| (v, None));
        let elsewhere = sheet.children_elsewhere().map(|e| {
            let named = Some(e.reference.clone()).filter(|r| !r.is_empty());
            (&e.view, named)
        });
        let details: Vec<(&DrawingView, Option<String>)> = own
            .chain(elsewhere)
            .filter(|(v, _)| !v.hidden && sheet.is_model_space_detail(v.id))
            .collect();
        if details.is_empty() {
            continue;
        }
        let evaluated = doc.evaluate_views(drawing, si);
        let height = drawing.defaults.label_height();
        let mut groups: Vec<Group> = Vec::new();
        for (view, reference) in details {
            let ViewKind::Detail {
                parent,
                center,
                radius,
                letter,
            } = &view.kind
            else {
                continue;
            };
            let shown = sheet.view(*parent).is_some_and(|p| !p.hidden);
            if let Some(&on) = evaluated.index_of.get(parent).filter(|_| shown) {
                let mark = DetailMark {
                    on,
                    center: *center,
                    radius: *radius,
                    letter: letter.clone(),
                    letter_height: height,
                    letter_offset: view.letter_offsets[0],
                    reference,
                };
                groups.push(detail_circle(&evaluated.views[on], &mark));
            }
            if let Some(&i) = evaluated.index_of.get(&view.id) {
                groups.extend(evaluated.views[i].label_group());
            }
        }
        let written = copy.get_or_insert_with(|| drawing.clone());
        written.space_mut(Some(si)).map_err(ApiError)?;
        let space = written.space_id(Some(si)).map_err(ApiError)?;
        let widths = LineWidths::of_drawing(&drawing.defaults);
        let drafting = written.drafting_for_commands().map_err(ApiError)?;
        let layer = drafting
            .tables
            .layers
            .by_name("0")
            .map_or(Handle::NONE, |l| l.handle);
        for item in groups.iter().flat_map(|g| &g.items) {
            let mut common = Common::on(layer);
            let kind = match item {
                Item::Arc {
                    pen,
                    center,
                    radius,
                    ..
                } => {
                    let hundredths = (pen.width_in(&widths) * 100.0).round() as i64;
                    common.lineweight = Lineweight::from_dxf(hundredths).unwrap_or_default();
                    EntityKind::Circle(Circle {
                        center: *center,
                        radius: *radius,
                    })
                }
                Item::Text {
                    at,
                    height,
                    angle,
                    anchor,
                    text,
                    ..
                } => EntityKind::Text(Text {
                    at: *at,
                    align_at: (*anchor != Anchor::Start).then_some(*at),
                    height: *height,
                    text: text.clone(),
                    rotation: *angle,
                    width_factor: 1.0,
                    oblique: 0.0,
                    style: drafting.tables.current_text_style,
                    // DXF 72: left, centered or right on the baseline.
                    halign: match anchor {
                        Anchor::Start => 0,
                        Anchor::Middle => 1,
                        Anchor::End => 2,
                    },
                    valign: 0,
                    flags: 0,
                }),
                _ => continue,
            };
            drafting.add(&space, common, kind);
        }
    }
    Ok(copy)
}

/// A version's name read (mitcad#5131).
pub(crate) fn dxf_version(name: &str) -> Result<DxfVersion, ApiError> {
    DxfVersion::named(name).ok_or_else(|| {
        ApiError(format!(
            "unknown DXF version “{name}” (expected r2000, r2004, r2007, r2010, r2013 or r2018)"
        ))
    })
}

/// A drawing and its drafting as a file gets them: with the layer of the
/// hidden frames, the marks of its details (`whole`: the sheets go with it)
/// and the view the Model tab shows. The drawing itself does not change.
fn for_a_file<K: Kernel>(
    doc: &Document<K>,
    drawing: &str,
    whole: bool,
    active: Option<ViewWindow>,
) -> Result<(Drawing, Drafting), ApiError> {
    let drawing = doc.find_drawing(drawing)?;
    if drawing.drafting.is_unread() {
        // What to do about it, as an edit's refusal (mitcad#5929).
        return Err(ApiError(
            "this drawing's 2D drafting could not be read when the design was opened, so it \
             cannot be exported: open the design from its project's folder with the project's \
             files in place, or open a saved version of the design from Version History"
                .to_owned(),
        ));
    }
    // A hidden frame's layer, Defpoints, added to what is written when the
    // drawing has none (mitcad#5813).
    let mut out = with_defpoints(drawing)?.unwrap_or_else(|| drawing.clone());
    // The circles, letters and labels of the details of its model space
    // views (mitcad#6960), in the whole drawing's layouts.
    if whole && let Some(marked) = with_detail_marks(doc, &out)? {
        out = marked;
    }
    let mut drafting = match out.drafting.get() {
        Some(d) => d.clone(),
        None => Drafting::new_in(out.drafting.units(), Handle(1)),
    };
    // The view the Model tab shows written as the active view (mitcad#5226).
    if active.is_some() && drafting.tables.active_view != active {
        drafting.set_active_view(active);
    }
    Ok((out, drafting))
}

/// A drawing's drafting and its sheets as the layouts of a DWG file
/// (mitcad#8119), with the view the Model tab shows.
pub(crate) fn for_a_dwg<K: Kernel>(
    doc: &Document<K>,
    drawing: &str,
    active: Option<[[f64; 2]; 2]>,
) -> Result<(Drafting, WriteOptions), ApiError> {
    let active = active.and_then(|[a, b]| ViewWindow::of_corners(a, b));
    let (drawing, drafting) = for_a_file(doc, drawing, true, active)?;
    let options = write_options(&drawing, &drafting);
    Ok((drafting, options))
}

/// Runs `drafting_export_dxf`: the drawing, or one of its blocks, written
/// as a DXF file, in its own version or the one chosen.
fn export<K: Kernel>(
    doc: &Document<K>,
    drawing: &str,
    path: &str,
    part: Part,
    version: Option<&str>,
    active: Option<ViewWindow>,
) -> Result<Value, ApiError> {
    let chosen = version.map(dxf_version).transpose()?;
    let (drawing, drafting) = for_a_file(doc, drawing, part.is_whole(), active)?;
    let (drawing, d) = (&drawing, &drafting);
    // The drawing's constraints go in MitCad's own records, those holding
    // an entity no longer there counted as not written; the file's own
    // constraint objects go back as they were read (mitcad#5117). A block
    // written alone takes neither. In a version chosen, what it has no
    // form for is left out or written in one it has (mitcad#5131); the
    // drawing itself does not change.
    let mut options = write_options(drawing, d);
    options.version = chosen;
    let written = written_version(d, &options);
    // A block, objects or the model space alone take only the entries
    // their entities use (Write Block, mitcad#5223).
    let (bytes, layouts, not_written, mut notes, left) = match part.source(drawing, d, path)? {
        Some((source, paths)) => {
            let (bytes, left) = write_wblock(d, &source, &paths, chosen).map_err(ApiError)?;
            (bytes, 0, 0, Vec::new(), left)
        }
        None => {
            let (formed, left): (Cow<'_, Drafting>, LeftOut) = match chosen {
                Some(_) => in_version(d, &written),
                // Its own version leaves out only regions (mitcad#6171).
                None => (Cow::Borrowed(d), regions_left_out(d, &written)),
            };
            let n = options.layouts.len();
            let bytes = write_bytes(d, &options);
            (bytes, n, not_carried(&formed), export_notes(&formed), left)
        }
    };
    notes.extend(left.notes(&written));
    std::fs::write(path, &bytes).map_err(|e| ApiError(format!("{path}: {e}")))?;
    Ok(json!({
        "path": path,
        "bytes": bytes.len(),
        "version": written,
        "layouts": layouts,
        "constraints_not_written": not_written,
        "left_out": left.entities,
        "notes": notes,
    }))
}
