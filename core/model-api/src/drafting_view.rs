// SPDX-License-Identifier: MIT
//! The drafting view (mitcad#4737; `reference/drafting.md` "2D drafting", "The
//! drafting view"): the query `drafting_view` gives what a window of a
//! drawing's model space, a sheet's paper space or a model space viewport
//! shows, tessellated at the view's pixel size, as tiles by chunk token
//! (`mitcad_drafting::render`). The asker keeps its tiles by token and
//! names those it holds (`known`): their chunks come back by token alone,
//! so that an edit sends again only the tiles of the chunks it changed;
//! the annotational constraints' tile likewise, by a token of its own that
//! changes only when they change (mitcad#5132).
//! A model space viewport's answer says, in its `viewport`, whether its
//! frame has Display Locked (mitcad#5826, `locked`), for the view's panel,
//! and how far the view is turned (mitcad#6837, `rotation`): the tiles are
//! the model space's, whatever the turn, so that a turn sends none again.
//! A detail view of one (mitcad#6960) is asked as it is; its answer's
//! `viewport` has its `circle`, which what it shows is cut to, and the
//! `rotation` of the view it is made from.
//! The answer carries the current user coordinate system of the place it
//! shows and the UCS icon's setting (mitcad#4902, `ucs`). A space with
//! constraints (mitcad#4753) adds what the view draws of them
//! (`constraints`: the symbols, the dynamic dimensional constraints, the
//! fully constrained entities' outlines and the conflicting constraints;
//! `mitcad_drafting::constraint::marks`, how each group stands kept
//! between views, mitcad#5132); a model space viewport's answer has none.
//!
//! A sheet that shows its plot styles (mitcad#5225, its plot settings'
//! `display_plot_styles`) has its paper space and its viewports drawn with
//! its plot style table's pens (`mitcad_drafting::plot::display_view`).
//!
//! While a block or an external reference is edited in place in a sheet's
//! paper space, its viewports are drawn faded, as the rest of the paper
//! space is (mitcad#6121).
//!
//! The store's spatial index answers it: nothing here walks every entity
//! of a space.
//!
//! `laid_out` counts the multiline texts the answer laid out
//! (mitcad#5321): a text's layout is kept between views
//! (`mitcad_drafting::text::cache`), so a view that asks again for a text
//! drawn before (a pan past the window it holds) counts none.

use std::collections::HashSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::drafting::plot::{PlotPens, display_view, settings_of};
use mitcad_model::drafting::render::{ViewSpec, render_view_holding};
use mitcad_model::drafting::text::layouts_made;
use mitcad_model::drafting::{ChunkToken, Drafting, Rect, SpaceId, UcsIcon, UcsPlace, UcsSet};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::drafting_def::sketch_item_of;
use mitcad_model_drawing::model_space_look::ModelSpaceLook;

/// The `drafting_view` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingViewQuery {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
    /// A sheet (from 0): its paper space, or with `view` one of its model
    /// space viewports; else the model space.
    #[serde(default)]
    sheet: Option<usize>,
    /// A model space viewport of the sheet, by its view's id: its window
    /// of the model space, its scale (for `$PSLTSCALE`) and the layers it
    /// freezes; or a detail of one (mitcad#6960).
    #[serde(default)]
    view: Option<u32>,
    /// Two opposite corners of the window, in the space's coordinates
    /// (the drawing's unit; a paper space's millimetres); a viewport's own
    /// window when left out with `view`.
    #[serde(default)]
    window: Option<[[f64; 2]; 2]>,
    /// The length of one pixel in the space's coordinates.
    pixel: f64,
    /// The height of the window the screen shows, which a point's size in
    /// percent (`$PDSIZE` below 0) is of; the window's own when left out.
    #[serde(default)]
    view_height: Option<f64>,
    /// The chunk tokens whose tiles the asker holds for the same window,
    /// pixel size and `style`.
    #[serde(default)]
    known: Vec<String>,
}

/// Runs `drafting_view`.
pub(crate) fn view<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingViewQuery,
) -> Result<Value, ApiError> {
    if !query.pixel.is_finite() || query.pixel <= 0.0 {
        return Err(ApiError("the pixel is a length above 0".to_owned()));
    }
    let drawing = doc.find_drawing(&query.drawing)?;
    let units = drawing.drafting.units();
    // A viewport: how it shows the model space, and its frozen layers.
    let mut viewport: Option<(ModelSpaceLook, Vec<mitcad_model::drafting::Handle>)> = None;
    // A detail's radius in the model space (mitcad#6960).
    let mut circle: Option<f64> = None;
    // Whether the viewport's frame has Display Locked (mitcad#5826).
    let mut frame_locked = false;
    if let Some(id) = query.view {
        let Some(si) = query.sheet else {
            return Err(ApiError("a view is on a sheet: give its sheet".to_owned()));
        };
        let Some(sheet) = drawing.sheets.get(si) else {
            return Err(ApiError(format!("{} has no sheet {si}", drawing.name)));
        };
        if sheet.view(id).is_none() {
            return Err(ApiError(format!("there is no view {id} on the sheet")));
        }
        let Some(seen) = drawing.model_space_shown(si, id) else {
            return Err(ApiError(format!("view {id} is no model space viewport")));
        };
        viewport = Some((seen.look, seen.frozen_layers));
        circle = seen.radius;
        frame_locked = super::drafting_viewports::locked(drawing, si, id);
    }
    let space = match (&viewport, query.sheet) {
        (Some(_), _) | (None, None) => SpaceId::Model,
        (None, Some(si)) => drawing.space_id(Some(si)).map_err(ApiError)?,
    };
    let window = match (query.window, &viewport) {
        (Some([a, b]), _) => {
            if !a.iter().chain(b.iter()).all(|v| v.is_finite()) {
                return Err(ApiError("the window's corners are points".to_owned()));
            }
            Rect::new(
                [a[0].min(b[0]), a[1].min(b[1])],
                [a[0].max(b[0]), a[1].max(b[1])],
            )
        }
        (None, Some((look, _))) => look.window,
        (None, None) => {
            return Err(ApiError(
                "drafting_view needs a window (or a viewport's view)".to_owned(),
            ));
        }
    };
    let mut answer = json!({
        "drawing": drawing.uid,
        "units": units,
    });
    if let Some((look, _)) = &viewport {
        // A model point p lies on the sheet at place + (p - middle) times
        // the sheet's millimetres per model unit, turned by the rotation.
        answer["viewport"] = json!({
            "window": [look.window.min, look.window.max],
            "middle": look.window.center(),
            "place": look.place,
            "scale": look.per_unit(),
            "rotation": look.turn.degrees(),
            "locked": frame_locked,
        });
        if let Some(radius) = circle {
            answer["viewport"]["circle"] =
                json!({"center": look.window.center(), "radius": radius});
        }
    }
    // The place's user coordinate system and the icon's setting
    // (mitcad#4902).
    let place = UcsPlace::of(&space, query.view.filter(|_| viewport.is_some()));
    let (current, icon) = drawing.drafting.get().map_or_else(
        || (UcsSet::world(), UcsIcon::default()),
        |d| (d.header.ucs.current_set(&place), d.header.ucs.icon),
    );
    answer["ucs"] = json!({
        "origin": current.ucs.origin,
        "angle": current.ucs.angle,
        "name": current.name,
        "world": current.ucs.is_world(),
        "icon": {"shown": icon.shown, "at_origin": icon.at_origin},
    });
    let Some(drafting) = drawing.drafting.get() else {
        answer["style"] = json!("");
        answer["chunks"] = json!([]);
        answer["tiles"] = json!([]);
        answer["shown"] = json!(0);
        answer["culled"] = json!(0);
        return Ok(answer);
    };
    let known: HashSet<ChunkToken> = known_tokens(drafting, &space, &query.known);
    let spec = ViewSpec {
        window,
        pixel: query.pixel,
        viewport_scale: viewport.as_ref().map(|(look, _)| look.scale),
        frozen_layers: viewport
            .as_ref()
            .map(|(_, frozen)| frozen.clone())
            .unwrap_or_default(),
        view_height: query.view_height.filter(|h| h.is_finite() && *h > 0.0),
    };
    // A sheet's own lines, arcs, texts and hatches are its items, which
    // the sheet draws (mitcad#729); its other entities are the view's.
    let paper = matches!(space, SpaceId::Paper(_));
    let tables = &drafting.tables;
    // The frames of its model space views with Show Frame off
    // (mitcad#5813): not drawn; the app draws them while their view is
    // selected or under the pointer.
    let hidden: Vec<mitcad_model::drafting::Handle> = match query.sheet {
        Some(si) if paper => drawing
            .hidden_frames(si)
            .into_iter()
            .map(|(_, h)| h)
            .collect(),
        _ => Vec::new(),
    };
    let skip = |e: &mitcad_model::drafting::Entity| {
        paper && (sketch_item_of(e, tables).is_some() || hidden.contains(&e.handle))
    };
    // A sheet shown with its plot styles (mitcad#5225).
    let pens = query
        .sheet
        .and_then(|si| drawing.sheets.get(si))
        .and_then(|sheet| sheet.paper.as_deref())
        .and_then(|key| PlotPens::display(drafting, &settings_of(drafting, key)));
    // The paper space a viewport lies in: an edit in place there fades what
    // the viewport shows (mitcad#6121).
    let on_sheet = viewport
        .as_ref()
        .and(query.sheet)
        .and_then(|si| drawing.sheets.get(si))
        .and_then(|sheet| sheet.paper.as_deref());
    // The multiline texts laid out for this answer (mitcad#5321): those
    // not laid out before in the same text and style are counted.
    let laid_before = layouts_made();
    // The annotational constraints' tile by its own token (mitcad#5132).
    let tiles = match &pens {
        Some(pens) => display_view(
            drafting,
            &space,
            &spec,
            &known,
            &query.known,
            &skip,
            on_sheet,
            pens,
        ),
        None => render_view_holding(
            drafting,
            &space,
            &spec,
            &known,
            &query.known,
            &skip,
            on_sheet,
        ),
    };
    let laid_out = layouts_made().saturating_sub(laid_before);
    // A frame hidden or shown again changes no chunk: the style says so, so
    // that the asker drops the tiles it holds and asks again (mitcad#5813).
    let tiles = tiles.map(|mut t| {
        if !hidden.is_empty() {
            let mut keys: Vec<String> = hidden.iter().map(|h| h.to_string()).collect();
            keys.sort();
            t.style = format!("{}-frames:{}", t.style, keys.join(","));
        }
        t
    });
    let Some(tiles) = tiles else {
        // A sheet without a paper space yet: nothing drawn.
        answer["style"] = json!("");
        answer["chunks"] = json!([]);
        answer["tiles"] = json!([]);
        answer["shown"] = json!(0);
        answer["culled"] = json!(0);
        return Ok(answer);
    };
    let tiles = serde_json::to_value(&tiles).map_err(|e| ApiError(e.to_string()))?;
    if let (Value::Object(out), Value::Object(tiles)) = (&mut answer, tiles) {
        out.extend(tiles);
    }
    answer["laid_out"] = json!(laid_out);
    if viewport.is_none()
        && let Some(marks) = constraint_marks(drafting, &space, &window, query.pixel)
    {
        answer["constraints"] =
            serde_json::to_value(&marks).map_err(|e| ApiError(e.to_string()))?;
    }
    Ok(answer)
}

/// What the view draws of a space's constraints (mitcad#4753); None when
/// it has none.
fn constraint_marks(
    drafting: &Drafting,
    space: &SpaceId,
    window: &Rect,
    pixel: f64,
) -> Option<mitcad_model::drafting::constraint::marks::Marks> {
    mitcad_model::drafting::constraint::marks::marks(drafting, space, window, pixel)
}

/// The tokens the asker holds that the space has now: an unknown one (a
/// chunk since changed) is left out.
fn known_tokens(drafting: &Drafting, space: &SpaceId, known: &[String]) -> HashSet<ChunkToken> {
    if known.is_empty() {
        return HashSet::new();
    }
    let held: HashSet<&str> = known.iter().map(String::as_str).collect();
    drafting
        .space(space)
        .map(|store| {
            store
                .chunk_tokens()
                .into_iter()
                .filter(|t| held.contains(t.value().to_string().as_str()))
                .collect()
        })
        .unwrap_or_default()
}
