// SPDX-License-Identifier: MIT
//! The model space put on a sheet (mitcad#5584; `reference/drafting.md` "2D drafting:
//! the model space on a sheet"): `drafting_add_viewport` makes a model space
//! viewport (a [`Subject::ModelSpace`] base view) of a window of the model
//! space at a scale, or fitted into a frame, with its paper space
//! `VIEWPORT`; `drafting_edit_viewport` changes its window, scale, place or
//! frame, pans and zooms it; each one undo step. The queries
//! `drafting_viewport_fit` (the scale and place a window fitted into a frame
//! takes) and `drafting_extents` (a space's extents) serve the previews.
//!
//! A viewport's scale is the sheet's ratio, sheet millimetres per model
//! millimetre (0.1 is 1:10), as the view keeps it; its frame on the sheet
//! is its window times the scale and the drawing's millimetres per unit,
//! about its place.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drafting_dxf::model_space_view;
use mitcad_model::Document;
use mitcad_model::drafting::dxf::show_middle;
use mitcad_model::drafting::kinds::Viewport;
use mitcad_model::drafting::properties::palette::VIEWPORT_LOCKED;
use mitcad_model::drafting::{EntityKind, Handle, Rect, SpaceId};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::{Drawing, Subject};
use mitcad_model_drawing::drafting_def::check_viewport;
use mitcad_model_drawing::view_frames_def::framed_views;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingViewportCommand {
        "drafting_add_viewport" => Add {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// The sheet (from 0) the view goes on.
            sheet: usize,
            /// Two opposite corners of the window of the model space it
            /// shows (the drawing's unit), in any order.
            window: [[f64; 2]; 2],
            /// The frame's middle on the sheet (sheet millimetres), with
            /// `scale`; the sheet's middle when left out.
            #[serde(default)]
            place: Option<[f64; 2]>,
            /// Sheet millimetres per model millimetre (0.1 is 1:10).
            #[serde(default)]
            scale: Option<f64>,
            /// Or two opposite corners of a frame on the sheet: the window
            /// fitted into it at the largest scale, in its middle.
            #[serde(default)]
            fit: Option<[[f64; 2]; 2]>,
            /// The paper space layer of its frame, by name or handle; the
            /// current layer when left out.
            #[serde(default)]
            layer: Option<String>,
            /// Instead of `place` (mitcad#5816): a point of the model space
            /// and the sheet point it goes on, so that the view is placed
            /// by that point (a symbol's connection point on a centre
            /// line) rather than by its middle.
            #[serde(default)]
            anchor: Option<ViewportAnchor>,
        },
        "drafting_edit_viewport" => Edit {
            drawing: String,
            /// The sheet (from 0) the view is on; found by `view` when
            /// left out.
            #[serde(default)]
            sheet: Option<usize>,
            /// The model space viewport, by its view id.
            view: u32,
            /// A new window (two opposite corners), the scale kept: the
            /// frame follows about the place.
            #[serde(default)]
            window: Option<[[f64; 2]; 2]>,
            /// A new place of the frame's middle on the sheet.
            #[serde(default)]
            place: Option<[f64; 2]>,
            /// A new scale, the window kept: the frame follows about the
            /// place.
            #[serde(default)]
            scale: Option<f64>,
            /// A new frame on the sheet (two opposite corners), the scale
            /// kept: the window grows or shrinks with it, the model staying
            /// where it is on the sheet.
            #[serde(default)]
            frame: Option<[[f64; 2]; 2]>,
            /// Moves the window by these model units (the model moves the
            /// other way on the sheet).
            #[serde(default)]
            pan: Option<[f64; 2]>,
            /// Zooms about the window's middle by this factor (2 shows half
            /// the window twice as large), the frame kept.
            #[serde(default)]
            zoom: Option<f64>,
            /// Show Frame (mitcad#5813): false hides the frame's outline on
            /// the sheet, in prints and in PDF and SVG files (a DXF or DWG
            /// file has it on `Defpoints`), true shows it again; the view
            /// and its frame's handles stay. A display locked allows it.
            #[serde(default)]
            show_frame: Option<bool>,
            /// Instead of `place` (mitcad#5816): moves the view so that a
            /// point of the model space lies on a sheet point, after the
            /// other changes.
            #[serde(default)]
            anchor: Option<ViewportAnchor>,
        },
    }
}

/// A model space view placed by one of its points (mitcad#5816): the
/// point of the model space (the drawing's unit) and where it goes on the
/// sheet (sheet millimetres).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ViewportAnchor {
    model: [f64; 2],
    at: [f64; 2],
}

impl ViewportAnchor {
    /// The place of a view of `window` at `scale` that puts the point on
    /// its sheet point.
    fn place(&self, window: &Rect, scale: f64, mm: f64) -> Result<[f64; 2], ApiError> {
        let model = point_of(self.model, "anchor's model point")?;
        let at = point_of(self.at, "anchor's sheet point")?;
        let middle = window.center();
        let k = scale * mm;
        Ok([
            at[0] - (model[0] - middle[0]) * k,
            at[1] - (model[1] - middle[1]) * k,
        ])
    }
}

/// The `drafting_viewport_fit` query: the scale and place of a window of
/// the model space fitted into a frame on a sheet.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingViewportFitQuery {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
    /// Two opposite corners of the window (the drawing's unit).
    window: [[f64; 2]; 2],
    /// Two opposite corners of the frame (sheet millimetres).
    frame: [[f64; 2]; 2],
}

/// The `drafting_extents` query: what a space's entities take.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingExtentsQuery {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
    /// A sheet (from 0): its paper space's; the model space's when left
    /// out.
    #[serde(default)]
    sheet: Option<usize>,
}

fn err(text: impl Into<String>) -> ApiError {
    ApiError(text.into())
}

/// The rectangle two opposite corners give; refused in words when a
/// coordinate is not a number or it has no width or no height.
fn rect_of(corners: [[f64; 2]; 2], what: &str) -> Result<Rect, ApiError> {
    let [a, b] = corners;
    if !a.iter().chain(b.iter()).all(|v| v.is_finite()) {
        return Err(err(format!("the {what}'s corners are points")));
    }
    let r = Rect::new(
        [a[0].min(b[0]), a[1].min(b[1])],
        [a[0].max(b[0]), a[1].max(b[1])],
    );
    if !(r.width() > 0.0 && r.height() > 0.0) {
        return Err(err(format!(
            "the {what} has no width or no height: give two opposite corners"
        )));
    }
    Ok(r)
}

/// A positive number; refused in words otherwise.
fn positive(value: f64, what: &str) -> Result<f64, ApiError> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(err(format!("the {what} is a positive number")))
    }
}

/// A point; refused in words when a coordinate is not a number.
fn point_of(p: [f64; 2], what: &str) -> Result<[f64; 2], ApiError> {
    if p.iter().all(|v| v.is_finite()) {
        Ok(p)
    } else {
        Err(err(format!("the {what} is a point")))
    }
}

/// The drawing's millimetres per model unit, as its viewports draw.
fn mm_of(drawing: &Drawing) -> f64 {
    let mm = drawing.drafting.units().to_mm(1.0);
    if mm.is_finite() && mm > 0.0 { mm } else { 1.0 }
}

/// The frame on the sheet of a window at a scale about its place.
fn frame_of(window: &Rect, scale: f64, mm: f64, place: [f64; 2]) -> Rect {
    let k = scale * mm;
    let half = [window.width() * k / 2.0, window.height() * k / 2.0];
    Rect::new(
        [place[0] - half[0], place[1] - half[1]],
        [place[0] + half[0], place[1] + half[1]],
    )
}

/// The largest scale at which a window fits a frame, and the frame's
/// middle.
fn fitted(window: &Rect, frame: &Rect, mm: f64) -> Result<(f64, [f64; 2]), ApiError> {
    let scale =
        (frame.width() / (window.width() * mm)).min(frame.height() / (window.height() * mm));
    if !(scale.is_finite() && scale > 0.0) {
        return Err(err("the window does not fit the frame at any scale"));
    }
    Ok((scale, frame.center()))
}

/// Refused in words: a drawing without 2D drafting, or one whose files are
/// not read.
fn usable(drawing: &Drawing) -> Result<(), ApiError> {
    if drawing.drafting.is_unread() {
        // What to do about it, as every edit's refusal (mitcad#5929).
        return Err(err(mitcad_model_drawing::drafting_def::UNREAD));
    }
    if drawing.drafting.get().is_none() {
        return Err(err(
            "the drawing has no 2D drafting: draw in its Model tab first",
        ));
    }
    Ok(())
}

/// The sheet's paper space's plain `VIEWPORT`s in draw order: those the
/// sheet's model space views are paired with (`view_frames_def.rs`), as
/// the DXF writer pairs them.
fn plain_frames(drawing: &Drawing, si: usize) -> Vec<Handle> {
    drawing.plain_frames(si)
}

/// A view's frame `VIEWPORT`, when it has one.
fn frame_entity(drawing: &Drawing, si: usize, view: u32) -> Option<Handle> {
    drawing.view_frame(si, view)
}

/// Whether a view's frame is shown (mitcad#5813, Show Frame).
fn frame_shown(drawing: &Drawing, si: usize, view: u32) -> bool {
    !drawing.sheets[si]
        .view(view)
        .and_then(|v| v.subject.as_ref())
        .is_some_and(Subject::frame_hidden)
}

/// Whether a view's frame has its display locked (also `drafting_view`'s
/// `viewport` answer, mitcad#5826).
pub(crate) fn locked(drawing: &Drawing, si: usize, view: u32) -> bool {
    let Some(handle) = frame_entity(drawing, si, view) else {
        return false;
    };
    drawing
        .paper(si)
        .and_then(|paper| paper.get(handle))
        .is_some_and(
            |e| matches!(&e.kind, EntityKind::Viewport(vp) if vp.flags & VIEWPORT_LOCKED != 0),
        )
}

/// A view's place, window, scale and frozen layers.
fn geometry(drawing: &Drawing, si: usize, view: u32) -> Option<([f64; 2], Rect, f64, Vec<Handle>)> {
    let v = drawing.sheets[si].view(view)?;
    let (window, scale, frozen) = v.subject.as_ref()?.model_space()?;
    Some((v.place, *window, scale, frozen.to_vec()))
}

/// A `VIEWPORT` shaped as a view's frame shows it.
fn shape(vp: &mut Viewport, place: [f64; 2], window: &Rect, scale: f64, mm: f64) {
    let paper = scale * mm;
    vp.center = place;
    vp.width = window.width() * paper;
    vp.height = window.height() * paper;
    vp.view_height = window.height();
    // A file's own one keeps its view target (mitcad#6841).
    show_middle(vp, window.center());
}

/// Writes a view's place, window and scale into its frame `VIEWPORT`,
/// made when it has none (`layer` its layer, else the current one; the
/// sheet's views before it without a frame get theirs first, so that each
/// view keeps its own); the frame's handle.
pub(crate) fn set_frame(
    drawing: &mut Drawing,
    si: usize,
    view: u32,
    layer: Option<Handle>,
) -> Result<Handle, ApiError> {
    let mm = mm_of(drawing);
    let views = framed_views(&drawing.sheets[si]);
    let k = views
        .iter()
        .position(|&id| id == view)
        .ok_or_else(|| err(format!("view {view} is hidden: show it first")))?;
    drawing.space_mut(Some(si)).map_err(ApiError)?;
    let key = drawing.paper_key(si);
    let space = SpaceId::Paper(key.clone());
    let mut frames = plain_frames(drawing, si);
    while frames.len() <= k {
        let id = views[frames.len()];
        let (place, window, scale, frozen) = geometry(drawing, si, id)
            .ok_or_else(|| err(format!("view {id} is no model space viewport")))?;
        let drafting = drawing.drafting_for_commands().map_err(ApiError)?;
        let next = drafting.papers.get(&key).map_or(2, |paper| {
            paper
                .iter()
                .filter_map(|e| match &e.kind {
                    EntityKind::Viewport(vp) => Some(vp.id.saturating_add(1)),
                    _ => None,
                })
                .fold(2, u32::max)
        });
        let mut vp = Viewport {
            center: [0.0, 0.0],
            width: 0.0,
            height: 0.0,
            id: next,
            status: i16::try_from(next).unwrap_or(i16::MAX),
            view_center: [0.0, 0.0],
            view_height: 0.0,
            twist: 0.0,
            view_direction: [0.0, 0.0, 1.0],
            view_target: [0.0, 0.0, 0.0],
            flags: 0,
            frozen_layers: frozen,
            clip: None,
            extra: Vec::new(),
        };
        shape(&mut vp, place, &window, scale, mm);
        let mut common = drafting.new_common();
        if id == view
            && let Some(layer) = layer
        {
            common.layer = layer;
        }
        let handle = drafting
            .add(&space, common, EntityKind::Viewport(Box::new(vp)))
            .ok_or_else(|| err("the sheet has no paper space"))?;
        frames.push(handle);
    }
    let handle = frames[k];
    let (place, window, scale, _) = geometry(drawing, si, view)
        .ok_or_else(|| err(format!("view {view} is no model space viewport")))?;
    let drafting = drawing.drafting_mut().map_err(ApiError)?;
    if let Some(paper) = drafting.papers.get_mut(&key) {
        paper.modify(handle, |e| {
            // A frame left over from a file (its view gone) taken for a new
            // view goes on the layer given too.
            if let Some(layer) = layer {
                e.common.layer = layer;
            }
            if let EntityKind::Viewport(vp) = &mut e.kind {
                shape(vp, place, &window, scale, mm);
            }
        });
    }
    Ok(handle)
}

/// What the commands answer of a view.
fn answer(drawing: &Drawing, si: usize, view: u32) -> Value {
    let Some((place, window, scale, _)) = geometry(drawing, si, view) else {
        return json!({"drawing": drawing.uid, "sheet": si, "view": view});
    };
    let frame = frame_of(&window, scale, mm_of(drawing), place);
    json!({
        "drawing": drawing.uid,
        "sheet": si,
        "view": view,
        "handle": frame_entity(drawing, si, view).map(|h| h.to_string()),
        "window": [window.min, window.max],
        "scale": scale,
        "place": place,
        "frame": [frame.min, frame.max],
        "locked": locked(drawing, si, view),
        "show_frame": frame_shown(drawing, si, view),
    })
}

/// Refused in words: a window and scale a viewport cannot keep, a frame
/// beyond numbers.
fn check(window: &Rect, scale: f64, mm: f64, place: [f64; 2]) -> Result<(), ApiError> {
    check_viewport(window, scale, &[]).map_err(ApiError)?;
    let frame = frame_of(window, scale, mm, place);
    if !(frame.is_finite() && frame.width() > 0.0 && frame.height() > 0.0) {
        return Err(err(
            "the view's frame on the sheet would have no size: choose another scale",
        ));
    }
    Ok(())
}

/// Runs `drafting_add_viewport` and `drafting_edit_viewport`, one undo step
/// each.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingViewportCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingViewportCommand::Add {
            drawing,
            sheet,
            window,
            place,
            scale,
            fit,
            layer,
            anchor,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            usable(old)?;
            if sheet >= old.sheets.len() {
                return Err(err(format!("{} has no sheet {sheet}", old.name)));
            }
            if anchor.is_some() && place.is_some() {
                return Err(err(
                    "a view is placed by its middle or by a point of it, not by both: give place \
                     or anchor",
                ));
            }
            let window = rect_of(window, "window")?;
            let mm = mm_of(old);
            let (scale, place) = match (scale, fit) {
                (Some(_), Some(_)) => {
                    return Err(err("give the view's scale or fit, not both"));
                }
                (None, None) => {
                    return Err(err(
                        "give the view's scale (with its place) or fit (a frame on the sheet)",
                    ));
                }
                (Some(scale), None) => {
                    let scale = positive(scale, "scale")?;
                    let place = match place {
                        Some(p) => point_of(p, "place")?,
                        None => {
                            let (w, h) = old.sheets[sheet].dimensions();
                            [w / 2.0, h / 2.0]
                        }
                    };
                    (scale, place)
                }
                (None, Some(frame)) => {
                    if place.is_some() {
                        return Err(err(
                            "a fitted view is placed in the middle of its frame: leave place out",
                        ));
                    }
                    let frame = rect_of(frame, "frame to fit")?;
                    fitted(&window, &frame, mm)?
                }
            };
            // Placed by a point of it (mitcad#5816), at the scale given or
            // fitted.
            let place = match anchor {
                Some(anchor) => anchor.place(&window, scale, mm)?,
                None => place,
            };
            check(&window, scale, mm, place)?;
            let layer = match layer {
                Some(text) => {
                    let tables = &old
                        .drafting
                        .get()
                        .ok_or_else(|| err("the drawing has no 2D drafting"))?
                        .tables;
                    Some(
                        tables
                            .layer_named(&text)
                            .ok_or_else(|| err(format!("the drawing has no layer {text}")))?,
                    )
                }
                None => None,
            };
            let mut changed = old.clone();
            let id = changed.next_view_id();
            changed.sheets[sheet].views.push(model_space_view(
                id,
                place,
                window,
                scale,
                Vec::new(),
            ));
            set_frame(&mut changed, sheet, id, layer)?;
            let result = answer(&changed, sheet, id);
            doc.set_drawing(uid, "Add Model Space View".to_owned(), changed)?;
            Ok(result)
        }
        DraftingViewportCommand::Edit {
            drawing,
            sheet,
            view,
            window,
            place,
            scale,
            frame,
            pan,
            zoom,
            show_frame,
            anchor,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            usable(old)?;
            let (si, found) = old
                .find_view(view)
                .ok_or_else(|| err(format!("the drawing has no view {view}")))?;
            if let Some(given) = sheet
                && given != si
            {
                return Err(err(format!(
                    "view {view} is on sheet {si}, not on sheet {given}"
                )));
            }
            let Some((&window0, scale0, _)) = found.subject.as_ref().and_then(Subject::model_space)
            else {
                return Err(err(format!("view {view} is no model space viewport")));
            };
            if found.hidden {
                return Err(err(format!("view {view} is hidden: show it first")));
            }
            let reshapes = window.is_some()
                || scale.is_some()
                || zoom.is_some()
                || pan.is_some()
                || frame.is_some();
            if !reshapes && place.is_none() && anchor.is_none() && show_frame.is_none() {
                return Err(err(
                    "drafting_edit_viewport needs something to change: window, place, scale, frame, pan, zoom, anchor or show_frame",
                ));
            }
            if anchor.is_some() && (place.is_some() || frame.is_some()) {
                return Err(err(
                    "a view is placed by its middle, its frame or a point of it, one of them: give \
                     place, frame or anchor",
                ));
            }
            if frame.is_some() && (window.is_some() || place.is_some()) {
                return Err(err(
                    "a new frame gives the view's window and place: give it without window and place",
                ));
            }
            if reshapes && locked(old, si, view) {
                return Err(err(
                    "The viewport's display is locked: unlock it first (Display Locked in its Properties).",
                ));
            }
            let mm = mm_of(old);
            let mut w = window0;
            let mut s = scale0;
            let mut p = found.place;
            if let Some(corners) = window {
                w = rect_of(corners, "window")?;
            }
            if let Some(scale) = scale {
                s = positive(scale, "scale")?;
            }
            if let Some(zoom) = zoom {
                let z = positive(zoom, "zoom factor")?;
                let c = w.center();
                let half = [w.width() / z / 2.0, w.height() / z / 2.0];
                w = Rect::new(
                    [c[0] - half[0], c[1] - half[1]],
                    [c[0] + half[0], c[1] + half[1]],
                );
                s *= z;
            }
            if let Some(d) = pan {
                let d = point_of(d, "pan")?;
                w = Rect::new(
                    [w.min[0] + d[0], w.min[1] + d[1]],
                    [w.max[0] + d[0], w.max[1] + d[1]],
                );
            }
            if let Some(corners) = frame {
                let f = rect_of(corners, "frame")?;
                // The model point under a sheet point stays under it.
                let k = s * mm;
                let middle = w.center();
                let model =
                    |q: [f64; 2]| [middle[0] + (q[0] - p[0]) / k, middle[1] + (q[1] - p[1]) / k];
                w = Rect::new(model(f.min), model(f.max));
                p = f.center();
            }
            if let Some(q) = place {
                p = point_of(q, "place")?;
            }
            // Placed by a point of it (mitcad#5816), as it is after the
            // other changes.
            if let Some(anchor) = anchor {
                p = anchor.place(&w, s, mm)?;
            }
            check(&w, s, mm, p)?;
            // Show Frame alone, as it is: nothing changes, no undo step.
            let shown = frame_shown(old, si, view);
            let moved = place.is_some() || anchor.is_some();
            if !reshapes && !moved && show_frame == Some(shown) {
                return Ok(answer(old, si, view));
            }
            let mut changed = old.clone();
            {
                let sheet = &mut changed.sheets[si];
                let index = sheet
                    .view_index(view)
                    .ok_or_else(|| err(format!("the drawing has no view {view}")))?;
                let v = &mut sheet.views[index];
                v.place = p;
                if let Some(Subject::ModelSpace {
                    window,
                    scale,
                    hide_frame,
                    ..
                }) = &mut v.subject
                {
                    *window = w;
                    *scale = s;
                    if let Some(show) = show_frame {
                        *hide_frame = !show;
                    }
                }
            }
            // A drawing sketch that follows the drafting stays on it
            // (mitcad#6831).
            changed.keep_sketches_on_drafting(si, view, &window0);
            set_frame(&mut changed, si, view, None)?;
            let result = answer(&changed, si, view);
            // Show Frame alone names its own undo step.
            let label = match show_frame {
                Some(true) if !reshapes && !moved => "Show Model Space View Frame",
                Some(false) if !reshapes && !moved => "Hide Model Space View Frame",
                _ => "Edit Model Space View",
            };
            doc.set_drawing(uid, label.to_owned(), changed)?;
            Ok(result)
        }
    }
}

/// Runs the `drafting_viewport_fit` query: the scale and place a window
/// takes fitted into a frame, and the frame made.
pub(crate) fn fit<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingViewportFitQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let window = rect_of(query.window, "window")?;
    let frame = rect_of(query.frame, "frame to fit")?;
    let mm = mm_of(drawing);
    let (scale, place) = fitted(&window, &frame, mm)?;
    let made = frame_of(&window, scale, mm, place);
    Ok(json!({
        "drawing": drawing.uid,
        "scale": scale,
        "place": place,
        "frame": [made.min, made.max],
    }))
}

/// Runs the `drafting_extents` query: what a space's entities take, null
/// for an empty space.
pub(crate) fn extents<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingExtentsQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    if let Some(si) = query.sheet
        && si >= drawing.sheets.len()
    {
        return Err(err(format!("{} has no sheet {si}", drawing.name)));
    }
    let bounds = drawing
        .space(query.sheet)
        .and_then(|space| space.bounds())
        .filter(Rect::is_finite);
    Ok(json!({
        "drawing": drawing.uid,
        "extents": bounds.map(|r| json!([r.min, r.max])),
    }))
}
