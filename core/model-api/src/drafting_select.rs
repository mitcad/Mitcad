// SPDX-License-Identifier: MIT
//! Selection and grips in a drawing's spaces (mitcad#4739; `reference/drafting.md`
//! "2D drafting", "Selection and grips"): the command `drafting_select`
//! changes the selection of a drawing's space by a click (cycling through
//! overlapping entities), a window or a crossing, all, previous, or by
//! handles, as MitCad's or the classic click rule has it, or by the
//! entities' properties (mitcad#5216: `filter`, Quick Select, and
//! `similar`, Select Similar); the query `drafting_selection` gives the
//! selection with its grips and, for a view's window, its highlight.
//!
//! The selection is the design's command line's (`drafting_line.rs`): a
//! command started takes it (noun-verb), and while a command asks for a
//! selection on that space, clicks and windows add to it, a filter or
//! Select Similar gives it what they find, and Enter gives it. It changes no drawing: no undo step comes of it.
//! Windows and clicks go through the space's spatial index; a filter and
//! Select Similar pass over the chunks whose summary shows they hold
//! nothing to find (`mitcad_drafting::quick_select`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drafting_line::{self, SelectionLine};
use mitcad_model::Document;
use mitcad_model::drafting::dynamic::dynamic_grips;
use mitcad_model::drafting::grips::{GRIP_LIMIT, grips};
use mitcad_model::drafting::quick_select::similar::{Compare, select_similar};
use mitcad_model::drafting::quick_select::{Apply, Filter, quick_select};
use mitcad_model::drafting::render::{ViewSpec, render_selected};
use mitcad_model::drafting::select::{self, ClickRule, Modifiers, WindowKind};
use mitcad_model::drafting::{Drafting, Handle, Rect, SpaceId};
use mitcad_model::kernel::Kernel;

/// How many handles an answer lists at most; `count` gives them all.
const LISTED: usize = 1000;

/// What `drafting_select` does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum How {
    /// A click at `at`: the entity nearest to it within `tolerance`.
    Click,
    /// A window or a crossing by `corners`.
    Window,
    /// Every selectable entity of the space.
    All,
    /// What the last command took.
    Previous,
    /// Nothing selected.
    Clear,
    /// `handles` instead.
    Set,
    /// `handles` added.
    Add,
    /// `handles` taken out.
    Remove,
    /// Quick Select (mitcad#5216): the entities `filter` finds.
    Filter,
    /// Select Similar (mitcad#5216): the entities like `handles` (left
    /// out: the selection), alike in `compare`.
    Similar,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingSelectCommand {
        "drafting_select" => Select {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            how: How,
            /// A click's point, in the space's unit.
            #[serde(default)]
            at: Option<[f64; 2]>,
            /// How far from `at` an entity is taken (the view: 5 pixels).
            #[serde(default)]
            tolerance: Option<f64>,
            /// Which of the entities under the click (from 0, nearest
            /// first, around again past the last).
            #[serde(default)]
            cycle: usize,
            /// The entity a cycled click takes the place of.
            #[serde(default)]
            replacing: Option<Handle>,
            /// A window's corners: where the drag started and ended.
            #[serde(default)]
            corners: Option<[[f64; 2]; 2]>,
            /// Window or crossing; left out, by the drag's direction.
            #[serde(default)]
            kind: Option<WindowKind>,
            /// Ctrl (Cmd on macOS) held.
            #[serde(default)]
            ctrl: bool,
            /// Shift held.
            #[serde(default)]
            shift: bool,
            /// MitCad's click rule or the classic one (the preference).
            #[serde(default)]
            rule: ClickRule,
            /// For set, add and remove; Select Similar's entities.
            #[serde(default)]
            handles: Vec<Handle>,
            /// Quick Select's choices (mitcad#5216): `scope`, `type`,
            /// `property`, `operator`, `value`, `apply`.
            #[serde(default)]
            filter: Option<Filter>,
            /// The properties Select Similar compares besides the type;
            /// left out, the layer and the name.
            #[serde(default)]
            compare: Option<Vec<Compare>>,
        },
    }
}

/// The `drafting_selection` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingSelectionQuery {
    drawing: String,
    #[serde(default)]
    sheet: Option<usize>,
    /// The view's window: with `pixel`, the highlight of the selected
    /// entities it shows.
    #[serde(default)]
    window: Option<[[f64; 2]; 2]>,
    /// A pixel's size in the space's unit.
    #[serde(default)]
    pixel: Option<f64>,
}

fn finite(p: &[f64; 2]) -> bool {
    p.iter().all(|v| v.is_finite())
}

/// The selection as an answer gives it: `count`, `handles` (the first
/// [`LISTED`]), `previous` (how many) and `selecting`.
fn selection_json(line: &SelectionLine<'_>) -> Value {
    let selection = line.line.selection();
    let listed: Vec<Handle> = selection.handles().iter().take(LISTED).copied().collect();
    json!({
        "count": selection.len(),
        "handles": listed,
        "previous": selection.previous().len(),
        "selecting": line.selecting,
    })
}

/// Runs `drafting_select`.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingSelectCommand,
) -> Result<Value, ApiError> {
    let DraftingSelectCommand::Select {
        drawing,
        sheet,
        how,
        at,
        tolerance,
        cycle,
        replacing,
        corners,
        kind,
        ctrl,
        shift,
        rule,
        handles,
        filter,
        compare,
    } = command;
    let found = doc.find_drawing(&drawing)?;
    let uid = found.uid;
    let keys = Modifiers { ctrl, shift };
    let result = drafting_line::with_selection(doc, found, sheet, |line, drafting, space| {
        select_in(
            line,
            drafting,
            space,
            Selecting {
                how,
                at,
                tolerance,
                cycle,
                replacing,
                corners,
                kind,
                keys,
                rule,
                handles,
                filter,
                compare,
            },
        )
    })??;
    let mut out = result;
    out["drawing"] = json!(uid.to_string());
    Ok(out)
}

/// The fields of a `drafting_select`.
struct Selecting {
    how: How,
    at: Option<[f64; 2]>,
    tolerance: Option<f64>,
    cycle: usize,
    replacing: Option<Handle>,
    corners: Option<[[f64; 2]; 2]>,
    kind: Option<WindowKind>,
    keys: Modifiers,
    rule: ClickRule,
    handles: Vec<Handle>,
    filter: Option<Filter>,
    compare: Option<Vec<Compare>>,
}

fn select_in(
    line: SelectionLine<'_>,
    drafting: &Drafting,
    space: &SpaceId,
    s: Selecting,
) -> Result<Value, ApiError> {
    // While a command asks for a selection, clicks and windows add to it
    // (Shift takes out) whatever the rule.
    let rule = if line.selecting {
        ClickRule::Classic
    } else {
        s.rule
    };
    let mut extra = json!({});
    {
        let selection = line.line.selection_mut();
        match s.how {
            How::Click => {
                let at =
                    s.at.filter(finite)
                        .ok_or_else(|| ApiError("a click needs `at`, a point".to_owned()))?;
                let tolerance = s.tolerance.unwrap_or(0.0);
                if !tolerance.is_finite() || tolerance < 0.0 {
                    return Err(ApiError(
                        "the tolerance is a length of 0 or more".to_owned(),
                    ));
                }
                let under = select::under(drafting, space, at, tolerance);
                let picked = (!under.is_empty()).then(|| under[s.cycle % under.len()]);
                if let Some(old) = s.replacing {
                    selection.remove(&[old]);
                }
                selection.click(rule, picked, s.keys);
                extra = json!({"picked": picked, "under": under.len()});
            }
            How::Window => {
                let [a, b] = s
                    .corners
                    .ok_or_else(|| ApiError("a window needs `corners`, two points".to_owned()))?;
                if !finite(&a) || !finite(&b) {
                    return Err(ApiError("the corners are pairs of numbers".to_owned()));
                }
                let kind = s.kind.unwrap_or_else(|| WindowKind::of_drag(a, b));
                let found = select::in_window(drafting, space, a, b, kind);
                let count = found.len();
                selection.window(rule, found, s.keys);
                extra = json!({"kind": kind, "found": count});
            }
            How::All => {
                let all = select::all(drafting, space);
                selection.window(rule, all, Modifiers::default());
            }
            How::Previous => selection.select_previous(rule),
            How::Clear => selection.clear(),
            // Quick Select and Select Similar (mitcad#5216): what they
            // find is the selection and the previous selection, or is
            // added to the selection (`apply` `append`).
            How::Filter => {
                let filter = s
                    .filter
                    .as_ref()
                    .ok_or_else(|| ApiError("a filter needs `filter`, its choices".to_owned()))?;
                let current = selection.handles().to_vec();
                let found = quick_select(drafting, space, filter, &current).map_err(ApiError)?;
                extra = json!({"found": found.len()});
                // `append` (mitcad#5453) adds what include or exclude found.
                selection.found(found, filter.apply == Apply::Append || filter.append);
            }
            How::Similar => {
                let sources = if s.handles.is_empty() {
                    selection.handles().to_vec()
                } else {
                    s.handles.clone()
                };
                let compare = s.compare.as_deref().unwrap_or(&Compare::DEFAULT[..]);
                let found = select_similar(drafting, space, &sources, compare).map_err(ApiError)?;
                extra = json!({"found": found.len()});
                selection.found(found, false);
            }
            How::Set | How::Add | How::Remove => {
                let store = drafting.space(space);
                let known: Vec<Handle> = s
                    .handles
                    .iter()
                    .copied()
                    .filter(|h| {
                        store
                            .and_then(|st| st.get(*h))
                            .is_some_and(|e| select::selectable(e, &drafting.tables))
                    })
                    .collect();
                if known.len() != s.handles.len() && s.how != How::Remove {
                    return Err(ApiError(
                        "the space has no such selectable entity (on a shown layer that is not locked)"
                            .to_owned(),
                    ));
                }
                match s.how {
                    How::Set => selection.set(known),
                    How::Add => {
                        selection.add(known);
                    }
                    _ => {
                        selection.remove(&s.handles);
                    }
                }
            }
        }
    }
    let mut out = selection_json(&line);
    if let (Value::Object(out), Value::Object(extra)) = (&mut out, extra) {
        out.extend(extra);
    }
    Ok(out)
}

/// Runs the `drafting_selection` query: the selection (`count`, `handles`,
/// `previous`, `selecting`), its `grips` (`handle`, `at`, `kind`; a dynamic
/// block reference's own of `kind` `dynamic` with their `shape`,
/// `parameter`, `label` and `direction`, mitcad#5230) when at most
/// [`GRIP_LIMIT`] entities are selected, and for a window and pixel
/// its `highlight` (`lines`, `fills`, `dots`, `texts`), how many it drew
/// (`drawn`) and whether some were left out (`more`).
pub(crate) fn selection<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingSelectionQuery,
) -> Result<Value, ApiError> {
    if let Some([a, b]) = &query.window
        && (!finite(a) || !finite(b))
    {
        return Err(ApiError(
            "the window's corners are pairs of numbers".to_owned(),
        ));
    }
    if query.pixel.is_some_and(|p| !p.is_finite() || p <= 0.0) {
        return Err(ApiError("the pixel is a length above 0".to_owned()));
    }
    let drawing = doc.find_drawing(&query.drawing)?;
    let uid = drawing.uid;
    let out = drafting_line::with_selection(doc, drawing, query.sheet, |line, drafting, space| {
        let mut out = selection_json(&line);
        let selection = line.line.selection();
        if selection.len() <= GRIP_LIMIT
            && let Some(store) = drafting.space(space)
        {
            let mut listed = Vec::new();
            for h in selection.handles() {
                if let Some(e) = store.get(*h) {
                    for g in grips(e) {
                        listed.push(json!({"handle": h, "at": g.at, "kind": g.kind}));
                    }
                    // A dynamic block reference's own (mitcad#5230).
                    for g in dynamic_grips(drafting, e) {
                        listed.push(json!({
                            "handle": h,
                            "at": g.at,
                            "kind": "dynamic",
                            "shape": g.shape,
                            "parameter": g.parameter,
                            "label": g.label,
                            "direction": g.direction,
                        }));
                    }
                }
            }
            out["grips"] = Value::Array(listed);
        }
        if let (Some([a, b]), Some(pixel)) = (query.window, query.pixel) {
            let spec = ViewSpec {
                window: Rect::new(a, b),
                pixel,
                viewport_scale: None,
                frozen_layers: Vec::new(),
                view_height: None,
            };
            if let Some(h) = render_selected(drafting, space, &spec, selection) {
                out["highlight"] = json!(h.group);
                out["drawn"] = json!(h.drawn);
                out["more"] = json!(h.more);
            }
        }
        out
    })?;
    let mut out = out;
    out["drawing"] = json!(uid.to_string());
    Ok(out)
}
