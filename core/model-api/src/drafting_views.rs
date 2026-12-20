// SPDX-License-Identifier: MIT
//! Named views of 2D drafting (mitcad#5226; `reference/drafting.md` "2D drafting:
//! named views"): `drafting_named_view` saves a window of the model space
//! or of a sheet's paper space under a name (by its middle and height, or
//! by two corners), renames a view, sets its category, description and
//! layer state, or deletes it, each one undo step; the query
//! `drafting_named_views` lists the views with their windows and the model
//! space's active view. Restoring a view is the app's: it shows the
//! window the query gives (the command line's View Restore gives it as a
//! view change).
//!
//! The work is the drafting crate's (`mitcad_drafting::named_views`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::named_views::{NamedView, ViewWindow};
use mitcad_model::drafting::{Drafting, SpaceId};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::Drawing;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingViewsCommand {
        "drafting_named_view" => Save {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// The view's name (any case finds it).
            name: String,
            /// A sheet (from 0): the view saved is of its paper space
            /// (paper millimetres); else of the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The window's middle, with `height`: saves the view.
            #[serde(default)]
            center: Option<[f64; 2]>,
            #[serde(default)]
            height: Option<f64>,
            /// The window's width; the height when left out.
            #[serde(default)]
            width: Option<f64>,
            /// Two opposite corners of the window: saves the view.
            #[serde(default)]
            window: Option<[[f64; 2]; 2]>,
            /// How far the view is turned, radians counter-clockwise; a
            /// view saved again keeps its own when left out.
            #[serde(default)]
            twist: Option<f64>,
            #[serde(default)]
            category: Option<String>,
            #[serde(default)]
            description: Option<String>,
            /// The layer state restored with it, by name.
            #[serde(default)]
            layer_state: Option<String>,
            /// A new name for the view.
            #[serde(default)]
            rename: Option<String>,
            /// Deletes the view.
            #[serde(default)]
            delete: bool,
        },
    }
}

/// The `drafting_named_views` query: a drawing's named views and its model
/// space's active view.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingNamedViewsQuery {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
}

/// The sheet (from 0) whose paper space is `key`.
fn sheet_of(drawing: &Drawing, key: &str) -> Option<usize> {
    drawing
        .sheets
        .iter()
        .position(|s| s.paper.as_deref() == Some(key))
}

fn window_json(w: &ViewWindow) -> Value {
    json!({
        "center": w.center,
        "height": w.height,
        "width": w.width,
        "window": [w.min(), w.max()],
    })
}

/// A view as the query and the command give it.
fn view_json(drawing: &Drawing, v: &NamedView) -> Value {
    let mut out = window_json(&v.window);
    out["name"] = json!(v.name);
    out["handle"] = json!(v.handle);
    out["space"] = json!(if v.paper.is_some() { "paper" } else { "model" });
    if let Some(key) = &v.paper {
        out["sheet"] = json!(sheet_of(drawing, key));
    }
    out["twist"] = json!(v.twist);
    if let Some(ucs) = v.ucs {
        out["ucs"] = json!({"origin": ucs.origin, "angle": ucs.angle});
    }
    for (key, text) in [
        ("category", &v.category),
        ("description", &v.description),
        ("layer_state", &v.layer_state),
    ] {
        if !text.is_empty() {
            out[key] = json!(text);
        }
    }
    out
}

/// The window a command gives: by its middle and height (and width), or by
/// two corners; None when it gives neither. Refused when it gives both, or
/// a window of no size.
fn given_window(
    center: Option<[f64; 2]>,
    height: Option<f64>,
    width: Option<f64>,
    window: Option<[[f64; 2]; 2]>,
) -> Result<Option<ViewWindow>, ApiError> {
    let by_middle = center.is_some() || height.is_some() || width.is_some();
    let made = match (window, by_middle) {
        (Some(_), true) => {
            return Err(ApiError(
                "give either window or center and height, not both".to_owned(),
            ));
        }
        (Some([a, b]), false) => ViewWindow::of_corners(a, b),
        (None, true) => {
            let (Some(center), Some(height)) = (center, height) else {
                return Err(ApiError(
                    "a view by its middle needs center and height".to_owned(),
                ));
            };
            ViewWindow::new(center, height, width.unwrap_or(height))
        }
        (None, false) => return Ok(None),
    };
    made.map(Some)
        .ok_or_else(|| ApiError("the view's window needs a size both ways".to_owned()))
}

/// Runs `drafting_named_view` as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingViewsCommand,
) -> Result<Value, ApiError> {
    let DraftingViewsCommand::Save {
        drawing,
        name,
        sheet,
        center,
        height,
        width,
        window,
        twist,
        category,
        description,
        layer_state,
        rename,
        delete,
    } = command;
    let old = doc.find_drawing(&drawing)?;
    let uid = old.uid;
    let mut changed = old.clone();
    if delete {
        let drafting = changed.drafting_mut().map_err(ApiError)?;
        let removed = drafting.delete_named_view(&name).map_err(ApiError)?;
        let label = format!("Delete view {}", removed.name);
        doc.set_drawing(uid, label, changed)?;
        return Ok(json!({"drawing": uid, "deleted": removed.name}));
    }
    let window = given_window(center, height, width, window)?;
    // The space it is saved in, made when the drawing has none yet.
    if window.is_some() {
        changed.space_mut(sheet).map_err(ApiError)?;
    }
    let space = changed.space_id(sheet).map_err(ApiError)?;
    let drafting: &mut Drafting = changed.drafting_for_commands().map_err(ApiError)?;
    let existed = drafting.named_view(&name).cloned();
    let mut label = match (&window, &existed) {
        (Some(_), _) => format!("Save view {}", name.trim()),
        (None, Some(v)) => format!("Edit view {}", v.name),
        (None, None) => return Err(ApiError("there is no view of that name".to_owned())),
    };
    if let Some(window) = window {
        let paper = match space {
            SpaceId::Model => None,
            SpaceId::Paper(key) => Some(key),
        };
        let twist = match (twist, &existed) {
            (Some(twist), _) => twist,
            (None, Some(v)) => v.twist,
            (None, None) => 0.0,
        };
        let ucs = existed.as_ref().and_then(|v| v.ucs);
        drafting
            .save_named_view(&name, paper, window, twist, ucs)
            .map_err(ApiError)?;
    } else if twist.is_some() {
        return Err(ApiError(
            "a twist is saved with the view's window: give the window".to_owned(),
        ));
    }
    drafting
        .set_named_view_details(
            &name,
            category.as_deref(),
            description.as_deref(),
            layer_state.as_deref(),
        )
        .map_err(ApiError)?;
    let mut current = name.trim().to_string();
    if let Some(to) = rename {
        drafting.rename_named_view(&name, &to).map_err(ApiError)?;
        if window.is_none() {
            label = format!("Rename view {} to {}", current, to.trim());
        }
        current = to.trim().to_string();
    }
    let view = drafting
        .named_view(&current)
        .cloned()
        .ok_or_else(|| ApiError("there is no view of that name".to_owned()))?;
    let mut result = view_json(&changed, &view);
    doc.set_drawing(uid, label, changed)?;
    result["drawing"] = json!(uid);
    Ok(result)
}

/// Runs the `drafting_named_views` query: each named view (`views`, its
/// window in its space's coordinates, its sheet for a paper space view)
/// and the model space's active view (`active`, none for the extents).
pub(crate) fn named_views<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingNamedViewsQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let (views, active): (Vec<Value>, Value) = match drawing.drafting.get() {
        Some(d) => (
            d.tables
                .views
                .iter()
                .map(|v| view_json(drawing, v))
                .collect(),
            d.tables
                .active_view
                .as_ref()
                .map_or(Value::Null, window_json),
        ),
        None => (Vec::new(), Value::Null),
    };
    Ok(json!({
        "drawing": drawing.uid,
        "views": views,
        "active": active,
    }))
}
