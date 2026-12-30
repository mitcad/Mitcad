// SPDX-License-Identifier: MIT
//! Snaps, tracking, polar tracking and ortho in a drawing's spaces
//! (mitcad#4738; `reference/drafting.md` "2D drafting", "Snaps and tracking"): the
//! query `drafting_snap` answers where a click at the pointer lands, from
//! the space's spatial index (nothing walks every entity), and the command
//! `drafting_snap_settings` sets a drawing's running snaps and guides (one
//! undo step).
//!
//! The query takes from the design's command line what its running command
//! asks, when it runs on that space: the base point of the step, a snap
//! override typed for the next point (`END`) and the temporary tracking
//! points typed (`TT`), and the user coordinate system. The points the
//! pointer acquires by resting on them (`time`) are kept beside the
//! document per space, until the step's base point changes. At a point
//! step that takes an object too (mitcad#5562: a dimension's first
//! extension line origin) the answer names the `object` a click takes
//! where no object snap point holds near the pointer.
//!
//! On a sheet with `sheet_snaps` (mitcad#7453: a command's point clicked in
//! the application) the point also snaps to what the views show of the
//! model, as the sheet's Line does (an edge's end, a straight edge's
//! middle, a circle's centre and quadrants), and lands on the drawing's
//! grid while its Snap to Grid is on and no object snap holds; `free`
//! (Shift or Alt held) leaves it where the pointer is.
//!
//! `running_changes` turns object snaps on or off over the drawing's running
//! ones for the query alone (mitcad#7755: the application's Object snap menu,
//! whose choices last while the drawing is open and are not saved).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, MutexGuard};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drafting_line;
use super::drawing_annotations::{DrawingAnnotationsOps, PickQuery};
use mitcad_model::Document;
use mitcad_model::drafting::command::{SnapOverride, pick};
use mitcad_model::drafting::snap::{
    self, Acquired, Guide, GuideLine, SnapAsk, SnapKind, Snapped, Tracker,
};
use mitcad_model::drafting::{DrawingUnits, Entity, Handle, Store};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::{Drawing, DrawingUid};
use mitcad_model_drawing::grid;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingSnapCommand {
        "drafting_snap_settings" => Settings {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// The running object snaps are on.
            #[serde(default)]
            object_snaps: Option<bool>,
            /// The running object snaps.
            #[serde(default)]
            running: Option<Vec<SnapKind>>,
            /// Object snap tracking.
            #[serde(default)]
            tracking: Option<bool>,
            /// Polar tracking.
            #[serde(default)]
            polar: Option<bool>,
            /// The polar increment angle, radians.
            #[serde(default)]
            polar_angle: Option<f64>,
            #[serde(default)]
            ortho: Option<bool>,
            /// Snap to the grid where nothing else holds.
            #[serde(default)]
            grid_snap: Option<bool>,
            /// The grid's spacing along x and y.
            #[serde(default)]
            grid: Option<[f64; 2]>,
        },
    }
}

/// The `drafting_snap` query: where a click at the pointer lands.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingSnapQuery {
    drawing: String,
    #[serde(default)]
    sheet: Option<usize>,
    /// The pointer, in the space's unit.
    at: [f64; 2],
    /// How far from the pointer an object snap reaches, in the space's
    /// unit.
    aperture: f64,
    /// The pointer's clock, seconds: resting on an object snap point
    /// acquires it for tracking. Left out, nothing is acquired.
    #[serde(default)]
    time: Option<f64>,
    /// The base point; left out, the running command's.
    #[serde(default)]
    base: Option<[f64; 2]>,
    /// An object snap override; left out, the one typed at the command
    /// line.
    #[serde(default)]
    snap: Option<SnapOverride>,
    /// Temporary tracking points besides those typed at the command line.
    #[serde(default)]
    tracking: Vec<[f64; 2]>,
    /// On a sheet also the points of its views and the drawing's Snap to
    /// Grid (mitcad#7453).
    #[serde(default)]
    sheet_snaps: bool,
    /// Placed freely (Shift or Alt held, mitcad#7453): no running snap, no
    /// tracking and no grid; ortho and a typed override hold.
    #[serde(default)]
    free: bool,
    /// Entities not snapped to (mitcad#7453): those a drag moves.
    #[serde(default)]
    except: Vec<Handle>,
    /// Object snaps turned on (`true`) or off over the drawing's running
    /// ones, for this query alone (mitcad#7755). One turned off is not taken
    /// from a view either.
    #[serde(default)]
    running_changes: BTreeMap<SnapKind, bool>,
}

/// The acquired points of each space's pointer (a drawing and a sheet,
/// None for the model space).
type Spaces = HashMap<(DrawingUid, Option<usize>), Acquiring>;

/// [`Spaces`], beside the document.
#[derive(Default)]
pub(crate) struct DraftingTrackers(Mutex<Spaces>);

/// One space's acquired points and the base point they were acquired for.
#[derive(Default)]
struct Acquiring {
    tracker: Tracker,
    base: Option<[f64; 2]>,
}

fn lock(trackers: &DraftingTrackers) -> MutexGuard<'_, Spaces> {
    match trackers.0.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Runs `drafting_snap_settings`.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingSnapCommand,
) -> Result<Value, ApiError> {
    let DraftingSnapCommand::Settings {
        drawing,
        object_snaps,
        running,
        tracking,
        polar,
        polar_angle,
        ortho,
        grid_snap,
        grid,
    } = command;
    let old = doc.find_drawing(&drawing)?;
    let uid = old.uid;
    let label = format!("Change the snaps of {}", old.name);
    let mut changed = old.clone();
    let drafting = changed.drafting_mut().map_err(ApiError)?;
    let header = drafting.header_mut();
    let mut snaps = header.snaps.clone();
    if let Some(on) = object_snaps {
        snaps.object_snaps = on;
    }
    if let Some(mut kinds) = running {
        kinds.sort();
        kinds.dedup();
        snaps.running = kinds;
    }
    if let Some(on) = tracking {
        snaps.tracking = on;
    }
    if let Some(on) = polar {
        snaps.polar = on;
    }
    if let Some(angle) = polar_angle {
        snaps.polar_angle = angle;
    }
    if let Some(on) = ortho {
        snaps.ortho = on;
    }
    if let Some(on) = grid_snap {
        snaps.grid_snap = on;
    }
    if let Some(spacing) = grid {
        snaps.grid = spacing;
    }
    snaps.check().map_err(ApiError)?;
    header.snaps = snaps.clone();
    // A command running on the drawing goes on (the toggles' keys are
    // pressed during one).
    let before = doc.revision();
    doc.set_drawing(uid, label, changed)?;
    drafting_line::snap_settings_changed(doc, before);
    Ok(json!({"drawing": uid, "snaps": snaps}))
}

/// Runs the `drafting_snap` query: the point a click there gives (`point`),
/// the object snap (`snap`) or the guide (`guide`) that holds it, the
/// entities it lies on, the lines to draw, a guide's `distance` and
/// `angle`, the `hint` at the pointer, the `acquired` tracking points,
/// how many entities were looked at (`looked_at`) and, at a point step
/// that takes an object too, the `object` a click takes (mitcad#5562).
pub(crate) fn snap_query<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingSnapQuery,
) -> Result<Value, ApiError> {
    let finite = |p: &[f64; 2]| p.iter().all(|v| v.is_finite());
    if !finite(&query.at)
        || query.base.as_ref().is_some_and(|b| !finite(b))
        || !query.tracking.iter().all(finite)
    {
        return Err(ApiError("the points are pairs of numbers".to_owned()));
    }
    if !query.aperture.is_finite() || query.aperture < 0.0 {
        return Err(ApiError("the aperture is a length of 0 or more".to_owned()));
    }
    if query.time.is_some_and(|t| !t.is_finite()) {
        return Err(ApiError("the time is a number of seconds".to_owned()));
    }
    let drawing = doc.find_drawing(&query.drawing)?;
    drawing.space_id(query.sheet).map_err(ApiError)?;
    let uid = drawing.uid;
    let mut settings = drawing
        .drafting
        .get()
        .map(|d| d.header.snaps.clone())
        .unwrap_or_default();
    // The changed kinds as the query has them; `object_snaps` stays the
    // master switch of all of them.
    settings
        .running
        .retain(|kind| !query.running_changes.contains_key(kind));
    let turned_on = query.running_changes.iter().filter(|(_, on)| **on);
    settings.running.extend(turned_on.map(|(kind, _)| *kind));
    if query.free {
        settings.object_snaps = false;
        settings.tracking = false;
        settings.polar = false;
        settings.grid_snap = false;
    }
    // A sheet's paper space is in millimetres.
    let units = match query.sheet {
        None => drawing.drafting.units(),
        Some(_) => DrawingUnits::default(),
    };
    let line = drafting_line::snap_state(doc, drawing, query.sheet);
    let base = query.base.or(line.base);
    let only = query.snap.or(line.snap);

    let trackers = doc.side_cache::<DraftingTrackers>();
    let mut map = lock(&trackers);
    let acquiring = map.entry((uid, query.sheet)).or_default();
    if acquiring.base != base {
        // A point given (or the command ended): the points acquired for
        // the step before are dropped.
        acquiring.tracker.clear();
        acquiring.base = base;
    }
    let temporary: Vec<Acquired> = line
        .tracking
        .iter()
        .chain(query.tracking.iter())
        .map(|p| Acquired::temporary(*p))
        .collect();
    let mut acquired = acquiring.tracker.acquired().to_vec();
    acquired.extend(temporary.iter().cloned());
    let empty = Store::<Entity>::new();
    let store = drawing.space(query.sheet).unwrap_or(&empty);
    let ask = SnapAsk {
        cursor: query.at,
        aperture: query.aperture,
        base,
        only,
        acquired: &acquired,
        ucs: line.ucs,
        settings: &settings,
    };
    // Into block references too, through their blocks (mitcad#4747).
    let snapped = match drawing.drafting.get() {
        Some(d) => snap::snap_in_except(&d.tables, &query.except, store, &ask),
        None => snap::snap(store, &ask),
    };
    // On a sheet the views' points too (mitcad#7453).
    let on_view = match query.sheet {
        Some(si) if query.sheet_snaps && !query.free => {
            view_point(doc, drawing, si, query, only, settings.object_snaps)
                .filter(|(_, found)| goes_first(&snapped, found.point, query.at))
        }
        _ => None,
    };
    let view = on_view.as_ref().map(|(view, _)| *view);
    let snapped = match on_view {
        Some((_, found)) => Snapped {
            looked_at: snapped.looked_at,
            ..found
        },
        None => snapped,
    };
    if let Some(time) = query.time {
        acquiring.tracker.rest(&snapped, time);
    }
    // A point step that takes an object too (mitcad#5562): an object of
    // its types under the pointer, away from an object snap point, is what
    // a click takes, at the pointer itself.
    let types: Vec<&str> = line.types.iter().map(String::as_str).collect();
    let drafted = drawing.drafting.get().filter(|_| !query.free);
    let object = drafted.and_then(|d| {
        let space = drawing.space_id(query.sheet).ok()?;
        pick::object_at(
            d,
            &space,
            &snapped,
            query.at,
            query.aperture,
            &types,
            settings.object_snaps && only.is_none(),
        )
    });
    let snapped = if object.is_some() {
        Snapped {
            looked_at: snapped.looked_at,
            ..Snapped::free(query.at)
        }
    } else {
        // The sheet's grid, where nothing else holds it (mitcad#7453).
        let on_sheet = query.sheet.is_some() && query.sheet_snaps && !query.free;
        match drawing.defaults.snapping_grid().filter(|_| on_sheet) {
            Some(step) => on_sheet_grid(snapped, query.at, step),
            None => snapped,
        }
    };
    let shown: Vec<&Acquired> = acquiring
        .tracker
        .acquired()
        .iter()
        .chain(temporary.iter())
        .collect();
    let mut out = serde_json::to_value(&snapped).map_err(|e| ApiError(e.to_string()))?;
    out["drawing"] = json!(uid);
    out["hint"] = json!(snapped.hint(&units, line.ucs));
    out["acquired"] = json!(shown);
    out["looked_at"] = json!(snapped.looked_at);
    if let Some(object) = object {
        out["object"] = json!(object);
    }
    if let Some(view) = view {
        out["view"] = json!(view);
    }
    Ok(out)
}

/// The point of a view of the sheet near the pointer that the sheet's Line
/// snaps to (`drawing_pick` with `"want": "snap"` and `"quadrants": true`;
/// mitcad#7453), within the aperture, and its view: an edge's end, a
/// straight edge's middle, the centre or a quadrant of a circle or an arc.
/// With an override typed the nearest point of that kind, whatever else is
/// nearer, else the nearest one while the running snaps are on, passing over
/// the kinds the query turns off (mitcad#7755).
fn view_point<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    sheet: usize,
    query: &DraftingSnapQuery,
    only: Option<SnapOverride>,
    running: bool,
) -> Option<(u64, Snapped)> {
    let wanted = match only {
        None | Some(SnapOverride::Tracking) if running => None,
        None | Some(SnapOverride::Tracking) => return None,
        Some(o) => Some(SnapKind::of_override(o)?),
    };
    let turned_off =
        |kind: SnapKind| wanted.is_none() && query.running_changes.get(&kind) == Some(&false);
    // With some kinds passed over the nearest of the others: all the points
    // within reach asked for, not the nearest alone.
    let listed = wanted.is_some()
        || [
            SnapKind::Endpoint,
            SnapKind::Midpoint,
            SnapKind::Center,
            SnapKind::Quadrant,
        ]
        .into_iter()
        .any(turned_off);
    if drawing.sheets.get(sheet)?.views.iter().all(|v| v.hidden) {
        return None;
    }
    // No pick is no snap, for whatever reason.
    let ask = |mut asked: Value| -> Option<Value> {
        asked["drawing"] = json!(query.drawing);
        asked["sheet"] = json!(sheet);
        let asked: PickQuery = super::parse(asked, "query").ok()?;
        doc.drawing_pick_json(&asked).ok()
    };
    let found = ask(json!({"at": query.at, "want": "snap", "quadrants": true,
                           "choices": listed}))?;
    let view = found["view"].as_u64()?;
    // A pick's distance from the pointer and its point, when it is one.
    let point_of = |answer: &Value| -> Option<(f64, Snapped)> {
        // The foot on a centre line is no point of the model.
        if answer["center_line"] == true {
            return None;
        }
        let at = [answer["at"][0].as_f64()?, answer["at"][1].as_f64()?];
        let away = distance(at, query.at);
        if away > query.aperture {
            return None;
        }
        let kind = point_kind(&ask, view, answer, at)?;
        if wanted.is_some_and(|w| w != kind) || turned_off(kind) {
            return None;
        }
        let point = Snapped {
            snap: Some(kind),
            ..Snapped::free(at)
        };
        Some((away, point))
    };
    let (_, point) = if listed {
        found["choices"]
            .as_array()?
            .iter()
            .filter_map(point_of)
            .min_by(|a, b| a.0.total_cmp(&b.0))?
    } else {
        point_of(&found)?
    };
    Some((view, point))
}

/// The object snap a view's point `at` is, of `drawing_pick`'s answer for
/// it; `ask` asks `drawing_pick` more of the same sheet.
fn point_kind(
    ask: &dyn Fn(Value) -> Option<Value>,
    view: u64,
    answer: &Value,
    at: [f64; 2],
) -> Option<SnapKind> {
    let mut pick = answer["pick"].as_object()?.clone();
    // The end or the middle of the straight line the view draws for a circle
    // seen edge on or a round face seen from the side (mitcad#7745).
    if answer["corner"] == true {
        return Some(SnapKind::Endpoint);
    }
    if answer["middle"] == true {
        return Some(SnapKind::Midpoint);
    }
    // A circle's or an arc's point farthest along the view's axes.
    if pick.contains_key("extreme") {
        return Some(SnapKind::Quadrant);
    }
    // One word for a circle's centre and a straight edge's middle: the edge
    // whole says which.
    if pick.get("point").is_some_and(|p| p == "center") {
        pick.remove("point");
        let whole = ask(json!({"view": view, "pick": pick}));
        let straight = whole.is_some_and(|whole| whole["seen"] == "line");
        return Some(if straight {
            SnapKind::Midpoint
        } else {
            SnapKind::Center
        });
    }
    // A round face's seam ends on its rim, and there its end stands for the
    // rim's quadrant.
    if answer["seam"] == true
        && let Some(round) = ask(json!({"view": view, "at": at, "want": "circle"}))
        && on_quadrant(&round["items"][0]["circle"], at)
    {
        return Some(SnapKind::Quadrant);
    }
    Some(SnapKind::Endpoint)
}

/// Whether `at` is a quadrant of a circle a view shows (`center` and
/// `radius` on the sheet).
fn on_quadrant(circle: &Value, at: [f64; 2]) -> bool {
    const SAME: f64 = 1e-6;
    let (Some(x), Some(y), Some(radius)) = (
        circle["center"][0].as_f64(),
        circle["center"][1].as_f64(),
        circle["radius"].as_f64(),
    ) else {
        return false;
    };
    let (dx, dy) = ((at[0] - x).abs(), (at[1] - y).abs());
    (dx <= SAME && (dy - radius).abs() <= SAME) || (dy <= SAME && (dx - radius).abs() <= SAME)
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Whether a view's point goes before what the drafting snapped to: before
/// no object snap and before one that is on a curve wherever the pointer is
/// (an extension, the nearest point, a parallel path), else when it is the
/// nearer to the pointer.
fn goes_first(drafted: &Snapped, point: [f64; 2], cursor: [f64; 2]) -> bool {
    match drafted.snap {
        None | Some(SnapKind::Extension | SnapKind::Nearest | SnapKind::Parallel) => true,
        Some(_) => distance(point, cursor) < distance(drafted.point, cursor) - 1e-9,
    }
}

/// A point of a sheet on the sheet's grid of `step` (mitcad#7453: the
/// drawing's Snap to Grid, as its `drawing_snap` puts a point), unless an
/// object snap or the drafting's own grid holds it. Ortho keeps its axis:
/// the point slides along it onto the grid. Polar tracking and tracking
/// give way.
fn on_sheet_grid(snapped: Snapped, cursor: [f64; 2], step: f64) -> Snapped {
    const ORIGIN: [f64; 2] = [0.0, 0.0];
    if snapped.snap.is_some() || snapped.guide == Some(Guide::Grid) {
        return snapped;
    }
    if snapped.guide == Some(Guide::Ortho)
        && let Some(from) = snapped.lines.first().map(|line| line.from)
    {
        let along = [snapped.point[0] - from[0], snapped.point[1] - from[1]];
        let to = grid::slide(snapped.point, along, ORIGIN, step);
        return Snapped {
            point: to,
            lines: vec![GuideLine { from, to }],
            distance: Some(distance(from, to)),
            ..snapped
        };
    }
    Snapped {
        guide: Some(Guide::Grid),
        looked_at: snapped.looked_at,
        ..Snapped::free(grid::on_grid(cursor, ORIGIN, step))
    }
}
