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

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drafting_line;
use mitcad_model::Document;
use mitcad_model::drafting::command::{SnapOverride, pick};
use mitcad_model::drafting::snap::{self, Acquired, SnapAsk, SnapKind, Snapped, Tracker};
use mitcad_model::drafting::{DrawingUnits, Entity, Store};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::DrawingUid;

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
    let settings = drawing
        .drafting
        .get()
        .map(|d| d.header.snaps.clone())
        .unwrap_or_default();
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
        Some(d) => snap::snap_in(&d.tables, store, &ask),
        None => snap::snap(store, &ask),
    };
    if let Some(time) = query.time {
        acquiring.tracker.rest(&snapped, time);
    }
    // A point step that takes an object too (mitcad#5562): an object of
    // its types under the pointer, away from an object snap point, is what
    // a click takes, at the pointer itself.
    let types: Vec<&str> = line.types.iter().map(String::as_str).collect();
    let object = drawing.drafting.get().and_then(|d| {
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
        snapped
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
    Ok(out)
}
