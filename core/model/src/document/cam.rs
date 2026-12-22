// SPDX-License-Identifier: MIT
//! CAM in the document (mitcad#1013, [`crate::cam`]): the commands on
//! setups, operations, machines and their tool libraries (each one undo
//! step, which recomputes nothing), and the queries that compute a
//! setup's toolpaths through the crate `mitcad-cam` and post-process them
//! to G-code.
//!
//! **Geometry.** A setup's work coordinates are resolved at the timeline
//! marker: Z from a plane, a planar face or an axis (the design's Z by
//! default), X from an axis or the plane's own X, the stock's box in
//! those axes (the bodies' bounding boxes grown by margins, or a stock
//! body's), and the origin at a point of the stock or of the model. An
//! operation's inputs become outlines in the work plane
//! ([`crate::cam::outline`]): a planar face's boundary from the kernel, a
//! sketch region's loops, edges and sketch curves chained, points for
//! holes; arcs about the tool axis stay arcs.
//!
//! **Out of date.** Each operation's fingerprint covers its definition,
//! its setup's, its tool, the resolved work frame and stock, its values
//! as the parameters evaluate them and the versions of the bodies and
//! sketches it reads. `cam_generate` records it in the operation; a
//! fingerprint that differs later marks the toolpath out of date.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::{Document, ModelError, invalid};
use crate::cam::engine::{self, CamError, Program, ProgramOp, Toolpath};
use crate::cam::library::{self, CamLibrary};
use crate::cam::outline::{self, Chain, Seg, WorkFrame};
use crate::cam::{
    CamBody, CamInput, CamMachine, CamOperation, CamOperationInput, CamSetup, CamSetupInput,
    CamState, CamToolInput, CamValue, Entry, LATHE_AXES, MAX_OPERATIONS, MAX_SETUPS, MachineOrigin,
    OperationKind, SetupRef, Stock, StockPoint, ValueKind, WcsOrigin, check_operation, check_setup,
};
use crate::cam::{DrillCycleType, ToolKind};
// Rest machining from earlier operations' cut (mitcad#2821).
use crate::cam::RestSource;
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::topo::TopoName;
use crate::transform::Transform;
use mitcad_cam::geom::{Contour, Region};
use mitcad_cam::ops::RestStockOp;
use mitcad_cam::ops::{ContourOp, DrillOp, FaceOp, PocketOp, RestOp, Side};
use mitcad_cam::stock::{self as sim, HeightMap, MAX_NODES, MIN_STEP, NODES_ACROSS_TOOL};
// The 3-axis operations (phase 3).
use crate::exchange::MeshTolerance;
use mitcad_cam::TriMesh;
use mitcad_cam::ops::{RasterOp, Roughing3dOp, Surface, WaterlineOp};
use mitcad_vec3::{cross, sub};

mod depths;
use depths::{BottomSource, ResolvedBottom};
// The values of an operation's empty fields for its panel (mitcad#2813).
mod auto_values;

// The stock simulation's query (mitcad#1013, phase 3).
mod simulate;
// Turning setups on a lathe (mitcad#1869).
mod turning;
// Live tools on a lathe with a C axis (mitcad#2067).
mod live;
// Machines and Tools…' libraries edited in place and tool tables
// (mitcad#2839).
mod tools;
// Standard tool libraries, tool cribs and the design's copies.
mod tool_libraries;
use crate::cam::{LiveMount, LivePlace};
// Posts of the user's own and the program last posted (mitcad#2838).
mod my_post;
use my_post::PostRecordFields;
// A Contour's outlines each cut on its own side (mitcad#3018).
mod contour_sides;
// Post Process of some of a setup's operations (mitcad#2806).
mod post_selection;
use post_selection::PostSelection;
// Select Chain: the loop of edges round the level face beside an edge
// (mitcad#3013).
mod chain;
// A mill setup's orientation, Y pick and flips (mitcad#3012).
mod work_axes;
// The part's bodies cut at a Contour's depths, for its leads and
// tangential extension (mitcad#3079).
mod contour_part;
// A Pocket's Stock Contours: its areas read against the setup's part,
// open where the part drops away (GitHub #1109).
mod stock_contours;
// Router Edge milling: a Router Edge's cut run with its own router bit
// (mitcad#2604, step 7).
mod router;
// Parts nested on stock sheets, a setup per sheet (mitcad#3362).
mod nest;
// The speeds and feeds calculator's query (`cam_cutting_calculate`).
mod cutting_calc;
mod playback;
mod setup_sheet;
mod timeline;
// What the player draws for each operation's tool (simulation S4a).
mod table;
mod tool_bodies;
// Holders of the user's own made from a part (TL6b).
mod part_holders;
// Toolpath patterns in the setup's program (PT1).
mod patterns;
// Sort by Tool (PT3).
mod sort;
// Hole selection: the holes of a setup's bodies (H1a).
mod fixture_library;
mod fixtures;
// B1: drilling hops along the retract height where the way is clear.
mod drill_hops;
mod heights;
pub(crate) mod holes;
// Post Process holds a program Simulate finds problems in (H8).
mod post_gate;
// A 3-axis operation's Boundary faces of any shape: the area they cover
// seen down the tool axis (mitcad#5415).
mod covered_faces;

/// A setup's work coordinates and stock at the timeline marker.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SetupFrame {
    frame: WorkFrame,
    /// The stock's box in work coordinates.
    stock_min: [f64; 3],
    stock_max: [f64; 3],
    /// The highest work Z of the bodies it machines.
    bodies_top: f64,
    /// The machined bodies' own box in work coordinates (the model box
    /// points); none without bodies.
    model_box: Option<([f64; 3], [f64; 3])>,
    /// Where tool changes and travel happen (work Z).
    safe_z: f64,
    /// The nest's sheet it machines (mitcad#3362): the indices of the
    /// nest and of its sheet.
    nest: Option<(usize, usize)>,
}

/// The outlines and points an operation's inputs give, in work
/// coordinates.
#[derive(Debug, Default)]
struct Outlines {
    /// Closed outlines nested into regions, each with its height.
    regions: Vec<(Region, f64)>,
    /// The outer outlines and the open ones.
    contours: Vec<(Contour, f64)>,
    /// Every outline: the islands' too.
    all: Vec<(Contour, f64)>,
    points: Vec<[f64; 2]>,
    /// The outlines' extent in the work plane.
    extent: Option<([f64; 2], [f64; 2])>,
    /// The sloped edge chains of a 2D Chamfer (mitcad#4157): the index of
    /// each in `contours` (its height there the mean) with its height at
    /// each vertex.
    sloped: Vec<(usize, Vec<f64>)>,
    /// Why picked sketch curves were left out (mitcad#5835): outlines that
    /// cross themselves or each other, with those nested with them.
    left_out: Vec<String>,
}

impl Outlines {
    fn widen(&mut self, contour: &Contour) {
        let mut points: Vec<[f64; 2]> = contour.vertices.iter().map(|v| v.pos()).collect();
        // An arc's own points, not only its ends.
        for segment in contour.segments() {
            if let Some((center, ccw)) = segment.arc {
                let sweep = engine::toolpath::arc_sweep(segment.start, segment.end, center, ccw);
                let start = (segment.start[1] - center[1]).atan2(segment.start[0] - center[0]);
                let radius = (segment.start[0] - center[0]).hypot(segment.start[1] - center[1]);
                // The sweep is signed: negative clockwise.
                for i in 1..16 {
                    let t = start + sweep * f64::from(i) / 16.0;
                    points.push([center[0] + radius * t.cos(), center[1] + radius * t.sin()]);
                }
            }
        }
        for p in points {
            let (lo, hi) = self.extent.get_or_insert((p, p));
            *lo = [lo[0].min(p[0]), lo[1].min(p[1])];
            *hi = [hi[0].max(p[0]), hi[1].max(p[1])];
        }
    }

    /// Closed outlines at a height: regions with islands.
    fn add_loops(&mut self, loops: Vec<Contour>, z: f64) {
        for region in outline::regions(&loops) {
            self.contours.push((region.outer.clone(), z));
            self.regions.push((region, z));
        }
        for contour in loops {
            self.widen(&contour);
            self.all.push((contour, z));
        }
    }

    fn add_chain(&mut self, chain: Chain) {
        if chain.contour.closed {
            self.add_loops(vec![chain.contour], chain.z);
        } else {
            self.widen(&chain.contour);
            self.contours.push((chain.contour.clone(), chain.z));
            self.all.push((chain.contour, chain.z));
        }
    }

    /// A sloped edge chain of a 2D Chamfer (mitcad#4157), open or closed,
    /// cut beside its line as an open edge or an outline is, its heights
    /// kept.
    fn add_sloped(&mut self, chain: Chain) {
        self.widen(&chain.contour);
        self.sloped.push((self.contours.len(), chain.heights));
        self.contours.push((chain.contour.clone(), chain.z));
        self.all.push((chain.contour, chain.z));
    }

    /// The heights of the sloped chain at `index` in `contours`, if it is
    /// one.
    fn sloped_heights(&self, index: usize) -> Option<&[f64]> {
        self.sloped
            .iter()
            .find(|(k, _)| *k == index)
            .map(|(_, h)| h.as_slice())
    }
}

/// The height of a sloped chain at the middle of its longest segment (by
/// its chord, as [`Document::cam_part_on_left`] picks it).
fn middle_height(c: &Contour, heights: &[f64]) -> f64 {
    let n = c.vertices.len();
    let chord = |i: usize| {
        let (a, b) = (c.vertices[i].pos(), c.vertices[(i + 1) % n].pos());
        (b[0] - a[0]).hypot(b[1] - a[1])
    };
    let count = if c.closed { n } else { n.saturating_sub(1) };
    (0..count)
        .max_by(|&a, &b| chord(a).total_cmp(&chord(b)))
        .and_then(|i| Some((heights.get(i)? + heights.get((i + 1) % n)?) / 2.0))
        .or_else(|| heights.first().copied())
        .unwrap_or_default()
}

/// Closed outlines all level at one height, or what is wrong.
fn level_loops(chains: Vec<Chain>, not_level: &str) -> Result<(Vec<Contour>, f64), String> {
    let z = chains.first().map(|c| c.z).unwrap_or_default();
    let mut loops = Vec::new();
    for chain in chains {
        if !chain.contour.closed {
            return Err("An outline of the operation does not close.".to_owned());
        }
        if !chain.level || (chain.z - z).abs() > outline::JOIN {
            return Err(not_level.to_owned());
        }
        loops.push(chain.contour);
    }
    Ok((loops, z))
}

/// A Pocket's open chains of sketch curves left out while it has closed
/// areas to clear (mitcad#5835).
const OPEN_LEFT_OUT: &str = "An open chain of sketch curves is left out and only the closed areas are cleared: close it with Join Open Ends in its sketch, or tick Stock Contours to clear it as an open pocket.";
/// Picked sketch curves whose outline crosses itself (mitcad#5835).
const CROSSES_ITSELF: &str = "An outline of the picked sketch curves crosses itself, so it is left out with the outlines nested with it: repair it in its sketch with Merge Regions or find the place with Check Sketch.";
/// Picked sketch curves whose outlines cross each other (mitcad#5835).
const CROSS_EACH_OTHER: &str = "Outlines of the picked sketch curves cross each other, so they are left out with the outlines nested with them: weld them into one with Merge Regions in their sketch.";

/// The closed chains of picked sketch curves a Pocket or a Contour leaves
/// out (mitcad#5835), by their index in `chains`: those that cross
/// themselves or another, and every closed chain nested with one of those
/// (inside it or around it), so that a counter of a letter left out is not
/// cut as an area of its own. Why goes to `notes`, once for each reason.
fn crossing_chains(chains: &[Chain], notes: &mut Vec<String>) -> BTreeSet<usize> {
    let closed: Vec<usize> = (0..chains.len())
        .filter(|i| chains[*i].contour.closed)
        .collect();
    let points: Vec<Vec<[f64; 2]>> = closed
        .iter()
        .map(|i| outline_points(&chains[*i].contour))
        .collect();
    let mut left: BTreeSet<usize> = BTreeSet::new();
    let mut itself = false;
    let mut each_other = false;
    for (k, p) in points.iter().enumerate() {
        if polyline_crosses_itself(p) {
            left.insert(k);
            itself = true;
        }
    }
    for a in 0..points.len() {
        for b in a + 1..points.len() {
            if polylines_cross(&points[a], &points[b]) {
                left.insert(a);
                left.insert(b);
                each_other = true;
            }
        }
    }
    if left.is_empty() {
        return BTreeSet::new();
    }
    // The outlines nested with one left out go with it.
    loop {
        let before = left.len();
        for k in 0..closed.len() {
            if left.contains(&k) {
                continue;
            }
            let ck = &chains[closed[k]].contour;
            let nested = left.iter().any(|j| {
                let cj = &chains[closed[*j]].contour;
                cj.encloses(ck, outline::JOIN) || ck.encloses(cj, outline::JOIN)
            });
            if nested {
                left.insert(k);
            }
        }
        if left.len() == before {
            break;
        }
    }
    if itself {
        notes.push(CROSSES_ITSELF.to_owned());
    }
    if each_other {
        notes.push(CROSS_EACH_OTHER.to_owned());
    }
    left.into_iter().map(|k| closed[k]).collect()
}

/// A closed outline's corners, its arcs in sixteen steps.
fn outline_points(c: &Contour) -> Vec<[f64; 2]> {
    let mut points = Vec::new();
    for segment in c.segments() {
        points.push(segment.start);
        if let Some((center, ccw)) = segment.arc {
            let sweep = engine::toolpath::arc_sweep(segment.start, segment.end, center, ccw);
            let start = (segment.start[1] - center[1]).atan2(segment.start[0] - center[0]);
            let radius = (segment.start[0] - center[0]).hypot(segment.start[1] - center[1]);
            for i in 1..16 {
                let t = start + sweep * f64::from(i) / 16.0;
                points.push([center[0] + radius * t.cos(), center[1] + radius * t.sin()]);
            }
        }
    }
    points
}

/// Whether two segments cross between their ends.
fn segments_cross(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let side = |p: [f64; 2], q: [f64; 2], r: [f64; 2]| {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    };
    let length = |p: [f64; 2], q: [f64; 2]| (q[0] - p[0]).hypot(q[1] - p[1]);
    // A point within a nanometre of the other segment's line is on it.
    let eps = 1e-6 * length(a, b).max(length(c, d));
    let opposite = |s: f64, t: f64| (s > eps && t < -eps) || (s < -eps && t > eps);
    opposite(side(c, d, a), side(c, d, b)) && opposite(side(a, b, c), side(a, b, d))
}

/// Whether a closed polyline crosses itself.
fn polyline_crosses_itself(p: &[[f64; 2]]) -> bool {
    let n = p.len();
    if n < 4 {
        return false;
    }
    for i in 0..n {
        for j in i + 2..n {
            // The last segment and the first are neighbours.
            if i == 0 && j == n - 1 {
                continue;
            }
            if segments_cross(p[i], p[(i + 1) % n], p[j], p[(j + 1) % n]) {
                return true;
            }
        }
    }
    false
}

/// Whether two closed polylines cross each other.
fn polylines_cross(a: &[[f64; 2]], b: &[[f64; 2]]) -> bool {
    let bounds = |p: &[[f64; 2]]| {
        p.iter().fold(
            ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
            |(lo, hi), q| {
                (
                    [lo[0].min(q[0]), lo[1].min(q[1])],
                    [hi[0].max(q[0]), hi[1].max(q[1])],
                )
            },
        )
    };
    let ((alo, ahi), (blo, bhi)) = (bounds(a), bounds(b));
    if alo[0] > bhi[0] || blo[0] > ahi[0] || alo[1] > bhi[1] || blo[1] > ahi[1] {
        return false;
    }
    let (n, m) = (a.len(), b.len());
    (0..n).any(|i| (0..m).any(|j| segments_cross(a[i], a[(i + 1) % n], b[j], b[(j + 1) % m])))
}

/// The fingerprint as the file records it.
/// The name of a duplicated operation (mitcad#3019): its name, without a
/// copy's number of its own, with the next number no operation of the
/// design has (" (2)", then " (3)"…).
fn duplicate_name(cam: &CamState, name: &str) -> String {
    let base = name
        .strip_suffix(')')
        .and_then(|rest| rest.rsplit_once(" ("))
        .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .map_or(name, |(base, _)| base);
    let taken = |candidate: &str| {
        cam.setups
            .iter()
            .flat_map(|s| &s.operations)
            .any(|o| o.name.trim().eq_ignore_ascii_case(candidate))
    };
    (2..)
        .map(|n| format!("{base} ({n})"))
        .find(|candidate| !taken(candidate))
        .unwrap_or_else(|| format!("{base} (2)"))
}

fn hex(fingerprint: u128) -> String {
    format!("{fingerprint:032x}")
}

/// An operation's state for a fingerprint.
fn state(op: &CamOperation, fingerprint: u128) -> &'static str {
    if op.suppressed {
        return "suppressed";
    }
    match &op.generated {
        None => "not_generated",
        Some(recorded) if *recorded == hex(fingerprint) => "up_to_date",
        Some(_) => "out_of_date",
    }
}

/// What the last Generate of each operation could not compute
/// (mitcad#2841): per operation id the fingerprint it failed at and the
/// reason in words. A side cache of the document: never saved or undone.
/// A failure counts only while the operation's fingerprint is still the
/// one it failed at, so an edit or an undo that changes its inputs leaves
/// it behind, and one that brings them back brings it back (Generate would
/// fail the same way). A setup that cannot be computed (its work frame,
/// no machine) records no operation failure: it is the setup's.
#[derive(Default)]
struct CamFailures(std::sync::Mutex<std::collections::HashMap<u32, (u128, String)>>);

impl CamFailures {
    /// Records an operation's outcome: its failure, or none (it computed,
    /// is suppressed or its setup failed).
    fn record(&self, id: u32, failure: Option<(u128, String)>) {
        let mut map = match self.0.lock() {
            Ok(map) => map,
            Err(poisoned) => poisoned.into_inner(),
        };
        match failure {
            Some(failure) => map.insert(id, failure),
            None => map.remove(&id),
        };
    }

    /// The reason an operation failed at this fingerprint, if it did.
    fn error(&self, id: u32, fingerprint: u128) -> Option<String> {
        let map = match self.0.lock() {
            Ok(map) => map,
            Err(poisoned) => poisoned.into_inner(),
        };
        map.get(&id)
            .filter(|(at, _)| *at == fingerprint)
            .map(|(_, error)| error.clone())
    }
}

/// The toolpaths computed (S4d, S4b): Simulate, the timeline, Generate and
/// Post all compute the setup, and a big toolpath takes seconds each time.
/// Kept by the setup, the operation and its fingerprint: the fingerprint
/// is what calls an operation up to date (everything its toolpath is
/// computed from, also the earlier operations a rest machining follows),
/// so the same key computes the same toolpath at any revision: editing one
/// operation leaves the others' kept and Generate computes only what
/// changed (the owner's wish of 8.12.2026: a 2D Contour edited must not
/// compute a big 3D Adaptive again). The newest [`KEPT_PER_OPERATION`] of
/// each operation (undo brings one back); only toolpaths that computed (a
/// failure is computed again). A side cache of the document: never saved
/// or undone.
#[derive(Default)]
struct CamComputed(std::sync::Mutex<CamComputedAt>);

#[derive(Default)]
struct CamComputedAt {
    /// Counts the toolpaths kept: the oldest of an operation goes first.
    stamp: u64,
    toolpaths: std::collections::HashMap<(u32, u32, u128), (u64, MilledOperation)>,
}

/// The toolpaths kept of one operation (its fingerprints now and before).
const KEPT_PER_OPERATION: usize = 3;

impl CamComputed {
    fn lock(&self) -> std::sync::MutexGuard<'_, CamComputedAt> {
        match self.0.lock() {
            Ok(kept) => kept,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn get(&self, key: (u32, u32, u128)) -> Option<MilledOperation> {
        let mut kept = self.lock();
        kept.stamp += 1;
        let stamp = kept.stamp;
        kept.toolpaths.get_mut(&key).map(|(used, milled)| {
            *used = stamp;
            milled.clone()
        })
    }

    fn keep(&self, key: (u32, u32, u128), milled: &MilledOperation) {
        let mut kept = self.lock();
        kept.stamp += 1;
        let stamp = kept.stamp;
        kept.toolpaths.insert(key, (stamp, milled.clone()));
        let (setup, op, _) = key;
        let mut mine: Vec<((u32, u32, u128), u64)> = kept
            .toolpaths
            .iter()
            .filter(|((s, o, _), _)| *s == setup && *o == op)
            .map(|(k, (used, _))| (*k, *used))
            .collect();
        if mine.len() > KEPT_PER_OPERATION {
            mine.sort_by_key(|(_, used)| std::cmp::Reverse(*used));
            for (old, _) in mine.into_iter().skip(KEPT_PER_OPERATION) {
                kept.toolpaths.remove(&old);
            }
        }
    }
}

/// An engine operation read from its JSON with the extra options, and
/// computed.
fn run<T: DeserializeOwned>(
    value: Value,
    extra: &Map<String, Value>,
    compute: impl FnOnce(&T) -> Result<Toolpath, CamError>,
) -> Result<Toolpath, String> {
    run_placed(value, extra, None, compute)
}

/// [`run`], a refusal about a place (the engine's `at`, work coordinates)
/// given with that place where `frame` puts it in the model (mitcad#3079):
/// the person reads the message, the place is painted, and the detail for
/// agents says where it is in work coordinates.
fn run_placed<T: DeserializeOwned>(
    value: Value,
    extra: &Map<String, Value>,
    frame: Option<&WorkFrame>,
    compute: impl FnOnce(&T) -> Result<Toolpath, CamError>,
) -> Result<Toolpath, String> {
    let op: T = read(value, extra)?;
    compute(&op).map_err(|e| placed_refusal(e, frame))
}

/// An engine's refusal as [`run_placed`] gives it: with its place, when it
/// is about one, where `frame` puts it in the model.
fn placed_refusal(e: CamError, frame: Option<&WorkFrame>) -> String {
    match (e.at, frame) {
        (Some(at), Some(frame)) => {
            let detail = format!(
                "{} At work X {:.3}, Y {:.3}, Z {:.3}.",
                e.message, at[0], at[1], at[2]
            );
            crate::notice::placed(
                e.message,
                crate::notice::NoticePlace::point(frame.to_model(at)),
                detail,
            )
        }
        _ => e.message,
    }
}

/// An engine operation read from its JSON with the extra options.
fn read<T: DeserializeOwned>(mut value: Value, extra: &Map<String, Value>) -> Result<T, String> {
    if let Value::Object(map) = &mut value {
        for (key, option) in extra {
            map.insert(key.clone(), option.clone());
        }
    }
    serde_json::from_value(value).map_err(|_| "The operation's values cannot be read.".to_owned())
}

/// The operation before `op` in its setup that cut with the tool a rest
/// machining is left by (its `from_tool`), not suppressed: its stock to
/// leave is what the bigger tool left on the walls.
fn rest_previous<'a>(setup: &'a CamSetup, op: &CamOperation) -> Option<&'a CamOperation> {
    let OperationKind::Rest {
        from_tool: Some(from),
        source: RestSource::BiggerTool,
    } = op.kind
    else {
        return None;
    };
    setup
        .operations
        .iter()
        .take_while(|o| o.id != op.id)
        .filter(|o| o.tool == from && !o.suppressed)
        .last()
}

/// The operations whose cut a rest machining works from (mitcad#2821),
/// in their order: none for a bigger tool; every earlier operation of its
/// setup that is not suppressed (Previous Operations); or the one chosen,
/// which must be an earlier operation of the same setup that is not
/// suppressed. Refused in words, with no clearance assumed instead.
fn rest_upstream<'a>(
    cam: &'a CamState,
    setup: &'a CamSetup,
    op: &CamOperation,
) -> Result<Option<Vec<&'a CamOperation>>, String> {
    let OperationKind::Rest { source, .. } = op.kind else {
        return Ok(None);
    };
    let earlier = || setup.operations.iter().take_while(|o| o.id != op.id);
    match source {
        RestSource::BiggerTool => Ok(None),
        RestSource::PreviousOperations => {
            let found: Vec<&CamOperation> = earlier().filter(|o| !o.suppressed).collect();
            if found.is_empty() {
                return Err(
                    "The rest machining follows the earlier operations of its setup, and \
                            none comes before it: add the roughing before it, or choose another \
                            source."
                        .to_owned(),
                );
            }
            Ok(Some(found))
        }
        RestSource::Operation { operation: None } => {
            Err("Choose the operation the rest machining follows.".to_owned())
        }
        RestSource::Operation {
            operation: Some(id),
        } => {
            if id == op.id {
                return Err(
                    "The rest machining cannot follow itself: choose an earlier operation."
                        .to_owned(),
                );
            }
            if let Some(found) = earlier().find(|o| o.id == id) {
                if found.suppressed {
                    return Err("The operation the rest machining follows is suppressed: \
                                unsuppress it, or choose another."
                        .to_owned());
                }
                return Ok(Some(vec![found]));
            }
            if setup.operations.iter().any(|o| o.id == id) {
                return Err(
                    "The operation the rest machining follows comes after it: move \
                            the rest machining below it, or choose an earlier operation."
                        .to_owned(),
                );
            }
            if cam
                .setups
                .iter()
                .any(|s| s.operations.iter().any(|o| o.id == id))
            {
                return Err(
                    "The operation the rest machining follows is in another setup: \
                            choose one of its own setup."
                        .to_owned(),
                );
            }
            Err("The operation the rest machining follows was deleted: choose another.".to_owned())
        }
    }
}

// What an operation's empty fields work out to, shared by its toolpath
// and the operation panels' Auto values (`cam_operation_auto`,
// mitcad#2813, `cam/auto_values.rs`).

/// Where an operation's cut starts and its tool travels (work Z).
#[derive(Debug, Clone, Copy)]
struct OpLevels {
    /// Its Top; the stock's top when empty.
    top: f64,
    /// Its Clearance Height; the setup's safe height when empty.
    clearance: f64,
    /// Its Retract Height; 2 mm above the top, at most the clearance,
    /// when empty.
    retract: f64,
    /// Its Feed Height (LK4a); the retract height when empty (none).
    feed: Option<f64>,
}

/// How far above the top rapids end when Retract Height is empty (mm).
const RETRACT_ABOVE_TOP: f64 = 2.0;

/// A value an empty field takes from the tool: `share` of its `of`
/// (`diameter`, `flutes`: its flute length, `flat`: the width its end
/// cuts flat).
#[derive(Debug, Clone, Copy)]
struct ToolShare {
    value: f64,
    of: &'static str,
    share: f64,
}

/// The step down of an operation whose Step Down is empty: a pecking
/// drill's diameter, a drill's flutes, a tenth of the diameter between
/// waterline levels, else the flutes or the diameter, the shorter.
fn default_step_down(kind: &OperationKind, tool: &crate::cam::CamTool) -> ToolShare {
    let whole = |value: f64, of: &'static str| ToolShare {
        value,
        of,
        share: 1.0,
    };
    match kind {
        OperationKind::Drill { peck: true, .. } => whole(tool.diameter, "diameter"),
        OperationKind::Drill { .. } => whole(tool.flute_length, "flutes"),
        // Waterline finishing's levels a tenth of the diameter apart.
        OperationKind::WaterlineFinish { .. } => ToolShare {
            value: tool.diameter / 10.0,
            of: "diameter",
            share: 0.1,
        },
        // A router bit's cut in one pass as deep as the bit cuts
        // (mitcad#2604, step 7).
        OperationKind::RouterEdge { .. } => whole(tool.flute_length, "flutes"),
        _ if tool.flute_length <= tool.diameter => whole(tool.flute_length, "flutes"),
        _ => whole(tool.diameter, "diameter"),
    }
}

/// A helix entry's radius when none is set: a quarter of the diameter.
fn default_helix_radius(diameter: f64) -> ToolShare {
    ToolShare {
        value: diameter / 4.0,
        of: "diameter",
        share: 0.25,
    }
}

/// The stepover the engine takes when an operation sets none (its
/// operation's `DEFAULT_STEPOVER_SHARE`); none for the operations that
/// space their passes otherwise (adaptive clearing, rest machining, the
/// contour, drilling and waterline finishing).
fn default_stepover(kind: &OperationKind, tool: &engine::Tool) -> Option<ToolShare> {
    use mitcad_cam::ops::{face, pocket, raster};
    let of = |of: &'static str, width: f64, share: f64| ToolShare {
        value: width * share,
        of,
        share,
    };
    match kind {
        OperationKind::Facing { .. } => {
            Some(of("diameter", tool.diameter, face::DEFAULT_STEPOVER_SHARE))
        }
        OperationKind::Pocket => Some(of(
            "flat",
            tool.flat_width(),
            pocket::DEFAULT_STEPOVER_SHARE,
        )),
        // 3D roughing's pockets are spaced for the tool's whole diameter.
        OperationKind::Roughing3d { adaptive: false } => Some(of(
            "diameter",
            tool.diameter,
            pocket::DEFAULT_STEPOVER_SHARE,
        )),
        OperationKind::RasterFinish { .. } => Some(of(
            "diameter",
            tool.diameter,
            raster::DEFAULT_STEPOVER_SHARE,
        )),
        _ => None,
    }
}

/// A facing's bottom when none is set: the top of the bodies it
/// machines, when that is below the cut's top.
fn facing_auto_bottom(sf: &SetupFrame, top: f64) -> Option<f64> {
    (sf.bodies_top < top - 1e-6).then_some(sf.bodies_top)
}

/// A clearing region's bottom when none is set: its floor, when that is
/// below the cut's top.
fn region_auto_bottom(z: f64, top: f64) -> Option<f64> {
    (z < top - 1e-6).then_some(z)
}

/// The outlines a contour follows: every one on the line, else the outer
/// and open ones.
fn contour_outlines(outlines: &Outlines, side: Side) -> &[(Contour, f64)] {
    if side == Side::On {
        &outlines.all
    } else {
        &outlines.contours
    }
}

/// The bodies could not be cut to check a 2D Chamfer's cone.
const CHAMFER_UNCUT: &str = "The part cannot be cut to check the chamfer mill against it.";

/// A 2D Chamfer's Chamfer Width when left out (mm).
pub(crate) const CHAMFER_WIDTH: f64 = 0.5;

/// A 2D Chamfer's Chamfer Tip Offset when left out, for a sharp tip (mm).
pub(crate) const CHAMFER_TIP_OFFSET: f64 = 0.5;

/// A flipped outline past a Contour's outlines (mitcad#3018).
const FLIPPED_PAST: &str =
    "A flipped outline is not one of the contour's outlines: take it out of Flipped Outlines.";

/// Whether a Contour's outline `k` (from 0, in the order of
/// [`contour_outlines`] beside the line) is flipped (mitcad#3018).
fn outline_flipped(op: &CamOperation, k: usize) -> bool {
    u32::try_from(k + 1).is_ok_and(|n| op.flipped_outlines.contains(&n))
}

/// The side a Contour cuts its outline `k` on: the other one from `side`
/// when it is flipped; every outline on the line with `side` On.
fn outline_side(op: &CamOperation, side: Side, k: usize) -> Side {
    match side {
        Side::Outside if outline_flipped(op, k) => Side::Inside,
        Side::Inside if outline_flipped(op, k) => Side::Outside,
        _ => side,
    }
}

/// A Contour's sides for the engine, one for each of its `count`
/// outlines (mitcad#3018); none on the line or with none flipped, so that
/// such an operation cuts as before. A flipped outline past them is
/// refused.
fn contour_sides(op: &CamOperation, side: Side, count: usize) -> Result<Vec<Side>, String> {
    if side == Side::On || op.flipped_outlines.is_empty() {
        return Ok(Vec::new());
    }
    if op
        .flipped_outlines
        .iter()
        .any(|&n| usize::try_from(n).unwrap_or(usize::MAX) > count)
    {
        return Err(FLIPPED_PAST.to_owned());
    }
    Ok((0..count).map(|k| outline_side(op, side, k)).collect())
}

/// The one side a Contour cuts all its `count` outlines on, for what
/// needs one (a cut-out's Bottom): the operation's when they differ.
fn uniform_side(op: &CamOperation, side: Side, count: usize) -> Side {
    let first = outline_side(op, side, 0);
    if (1..count).all(|k| outline_side(op, side, k) == first) {
        first
    } else {
        side
    }
}

/// A contour's or a drilling's Bottom on a mill: the one set; with Bottom
/// empty the stock's bottom for a saved operation that keeps it (no
/// `auto_bottom_from_selection`), else what its picks resolve.
fn mill_bottom(
    op: &CamOperation,
    sf: &SetupFrame,
    bottom_given: Option<f64>,
    from_selection: &dyn Fn() -> Result<ResolvedBottom, String>,
) -> Result<ResolvedBottom, String> {
    match bottom_given {
        Some(z) => Ok(ResolvedBottom::new(z, BottomSource::Explicit)),
        None if !op.auto_bottom_from_selection => Ok(ResolvedBottom::new(
            sf.stock_min[2],
            BottomSource::LegacyStockBottom,
        )),
        None => from_selection(),
    }
}

#[derive(Debug, Clone)]
struct MilledOperation {
    program: ProgramOp,
    bottom: Option<ResolvedBottom>,
    /// What the operation left unused, in words (an entry position by an
    /// open outline, LK5a).
    notes: Vec<String>,
}

/// One operation of a setup as computed.
#[derive(Debug, Clone)]
struct Computed {
    id: u32,
    name: String,
    fingerprint: u128,
    /// None for a suppressed operation.
    result: Option<Result<MilledOperation, String>>,
}

/// What [`Document::compute_cam_setup`] gives.
struct SetupRun<'a> {
    frame: Result<SetupFrame, String>,
    machine: Option<&'a CamMachine>,
    operations: Vec<Computed>,
}

const NO_MACHINE: &str = "Choose a machine for the setup: the tools are in its tool library.";
const GONE_BODY: &str = "A body the operation reads is not in the design at the timeline marker.";
const NO_OUTLINES: &str =
    "The contour has no outlines: pick faces, profiles, edges or sketch curves.";
const NO_KIND: &str = "An operation needs its kind: Facing, Contour, Pocket, Adaptive Clearing, Rest Machining, Drill, 3D Roughing, Raster Finishing, Waterline Finishing, or on a lathe Turn Facing, Turn Roughing, Turn Finishing, Grooving, Parting Off or Threading.";
/// Adaptive clearing's maximum engagement out of its range (mitcad#2824;
/// the engine's own words).
const MAX_ENGAGEMENT: &str =
    "The maximum engagement must be more than 0 and less than 180 degrees.";

/// Adaptive clearing's Optimal Load out of its range.
const OPTIMAL_LOAD: &str =
    "The Optimal Load must be more than 0 and less than the tool's diameter.";

/// How far the meshes the 3-axis operations machine may be from the
/// bodies' surfaces (mm): the toolpaths follow the meshes.
pub const CAM_SURFACE_DEVIATION: f64 = 0.005;

/// A lathe's own work zero asked of a mill's setup.
const LATHE_ZERO_ON_MILL: &str = "The front or back of the part and the front of the stock are \
                                  work zeros of a lathe: pick a stock point or a point.";

/// A flat face or a plane picked as a mill's work zero (mitcad#2761).
const LATHE_FACE_ZERO_ON_MILL: &str = "A flat face or a plane is a work zero of a lathe: on a mill \
                                       pick a vertex, a point or a circular edge's center.";

impl<K: Kernel> Document<K> {
    /// The design's CAM: its machines and setups.
    pub fn cam(&self) -> &CamState {
        &self.state.cam
    }

    /// A setup's index by its id or name.
    pub fn cam_setup_index(&self, setup: &SetupRef) -> Result<usize, ModelError> {
        let setups = &self.state.cam.setups;
        match setup {
            SetupRef::Id(id) => setups.iter().position(|s| s.id == *id),
            SetupRef::Name(name) => setups
                .iter()
                .position(|s| s.name.trim().eq_ignore_ascii_case(name.trim())),
        }
        .ok_or_else(|| invalid("There is no such CAM setup."))
    }

    /// Commits a changed CAM state as one undo step that recomputes
    /// nothing; none when nothing changed.
    fn commit_cam<T>(&mut self, cam: CamState, label: &str, value: T) -> Result<T, ModelError> {
        if cam == self.state.cam {
            return Ok(value);
        }
        let label = label.to_owned();
        self.apply_with(move |state| {
            state.cam = cam;
            Ok((label, value, false))
        })
    }

    // Values and references.

    fn cam_value(&self, value: &Option<CamValue>, kind: ValueKind) -> Result<Option<f64>, String> {
        value
            .as_ref()
            .map(|v| v.evaluate(self.parameters(), kind))
            .transpose()
    }

    // Placements: CAM's references are read in their components'
    // coordinates and placed where the occurrence they were picked in
    // places them (see `CamInput`).

    /// The component a reference's geometry belongs to; none for fixed
    /// geometry and the origin's datums.
    fn cam_ref_owner(&self, reference: &GeomRef) -> Option<ComponentUid> {
        match reference {
            GeomRef::Face { body, .. }
            | GeomRef::Edge { body, .. }
            | GeomRef::Vertex { body, .. }
            | GeomRef::Body(body) => self.body_component(*body),
            GeomRef::Datum(feature)
            | GeomRef::SketchCurves {
                sketch: feature, ..
            }
            | GeomRef::SketchPoint {
                sketch: feature, ..
            }
            | GeomRef::Mount { feature, .. } => self.feature(*feature).map(|f| f.component),
            _ => None,
        }
    }

    /// The occurrences from the design's root that place what a CAM
    /// reference reads: the path it was picked in, which must end in the
    /// component that owns it (`owner`); when none was kept, the owner's
    /// only placement (the root's own geometry and a component placed
    /// nowhere: none). A component placed more than once needs the path.
    fn cam_path(
        &self,
        owner: Option<ComponentUid>,
        occurrence: &OccurrencePath,
    ) -> Result<Vec<OccurrenceUid>, String> {
        if !occurrence.is_empty() {
            let component = path_component(self.assembly(), ComponentUid::ROOT, &occurrence.0)
                .map_err(|_| "A placement a CAM input was picked in is gone.".to_owned())?;
            if owner.is_some_and(|owner| owner != component) {
                return Err(
                    "A CAM input is not in the component placed where it was picked.".to_owned(),
                );
            }
            return Ok(occurrence.0.clone());
        }
        let Some(owner) = owner.filter(|owner| !owner.is_root()) else {
            return Ok(Vec::new());
        };
        let mut paths = self.assembly().paths_to(owner);
        match paths.len() {
            0 => Ok(Vec::new()),
            1 => Ok(paths.remove(0)),
            _ => Err(
                "A CAM input is in a component placed more than once: pick it in one of its placements."
                    .to_owned(),
            ),
        }
    }

    /// From the coordinates of a reference's component to the design's
    /// (see [`Self::cam_path`]).
    fn cam_placement(
        &self,
        owner: Option<ComponentUid>,
        occurrence: &OccurrencePath,
    ) -> Result<Transform, String> {
        self.cam_path(owner, occurrence)
            .map(|path| self.path_transform(&path))
    }

    /// Where an operation's input is placed; the stock is in the design's
    /// coordinates.
    fn cam_input_placement(&self, input: &CamInput) -> Result<Transform, String> {
        let Some(occurrence) = input.occurrence() else {
            return Ok(Transform::IDENTITY);
        };
        let owner = match (input, input.source()) {
            (CamInput::Point { at, .. }, _) => self.cam_ref_owner(at),
            (_, (Some(body), _)) => self.body_component(body),
            (_, (_, Some(sketch))) => self.feature(sketch).map(|f| f.component),
            _ => None,
        };
        self.cam_placement(owner, occurrence)
    }

    /// A body of a setup with its placement.
    fn cam_body_placed(&self, body: &CamBody) -> Result<(BodyUid, Transform), String> {
        self.cam_placement(self.body_component(body.body), &body.occurrence)
            .map(|placement| (body.body, placement))
    }

    /// A point reference, or an axis's point (a hole's cylindrical face),
    /// in the design, placed by the occurrence it was picked in.
    fn cam_point(&self, at: &GeomRef, occurrence: &OccurrencePath) -> Result<[f64; 3], String> {
        let point = match self.resolve_point(at) {
            Ok(point) => point,
            Err(_) => self
                .resolve_axis(at)
                .map(|axis| axis.origin)
                .map_err(|_| "A point of the CAM setup or operation cannot be found.".to_owned())?,
        };
        let placement = self.cam_placement(self.cam_ref_owner(at), occurrence)?;
        Ok(placement.apply_point(point))
    }

    /// A flat face's or a plane's origin in the design, placed by the
    /// occurrence it was picked in (a lathe's work zero, mitcad#2761);
    /// none when the reference is not planar, the placement's problem
    /// when it cannot be placed.
    fn cam_plane_origin(
        &self,
        at: &GeomRef,
        occurrence: &OccurrencePath,
    ) -> Option<Result<[f64; 3], String>> {
        let plane = self.resolve_plane(at).ok()?;
        Some(
            self.cam_placement(self.cam_ref_owner(at), occurrence)
                .map(|placement| placement.apply_point(plane.origin)),
        )
    }

    /// A direction of the work coordinates in the design: a plane's
    /// normal and X (`None` for an axis), else an axis's direction, as
    /// the occurrence places them; none when it is not found.
    fn cam_direction(
        &self,
        reference: &GeomRef,
        occurrence: &OccurrencePath,
        plane_first: bool,
    ) -> Option<([f64; 3], Option<[f64; 3]>)> {
        let placement = self
            .cam_placement(self.cam_ref_owner(reference), occurrence)
            .ok()?;
        if plane_first && let Ok(plane) = self.resolve_plane(reference) {
            return Some((
                placement.apply_vector(cross(plane.x_axis, plane.y_axis)),
                Some(placement.apply_vector(plane.x_axis)),
            ));
        }
        let axis = self.resolve_axis(reference).ok()?;
        Some((placement.apply_vector(axis.direction), None))
    }

    /// The bodies a setup machines, each with its placement: its own,
    /// else every body as placed in the design but the stock body.
    fn cam_setup_bodies(&self, setup: &CamSetup) -> Result<Vec<(BodyUid, Transform)>, String> {
        Ok(self
            .cam_setup_bodies_at(setup)?
            .into_iter()
            .map(|(body, placement, _)| (body, placement))
            .collect())
    }

    /// [`Document::cam_setup_bodies`] with the occurrence each is placed
    /// by (H1a: a hole's input in that placement); a nest's copies have
    /// none.
    fn cam_setup_bodies_at(
        &self,
        setup: &CamSetup,
    ) -> Result<Vec<(BodyUid, Transform, OccurrencePath)>, String> {
        // A nest's sheet (mitcad#3362): the copies on it.
        if let Some(at) = self.cam_nest_sheet(setup)? {
            return Ok(self
                .cam_nest_bodies(at)
                .into_iter()
                .map(|(body, placement)| (body, placement, OccurrencePath::default()))
                .collect());
        }
        if !setup.bodies.is_empty() {
            return setup
                .bodies
                .iter()
                .map(|body| {
                    self.cam_body_placed(body)
                        .map(|(uid, placement)| (uid, placement, body.occurrence.clone()))
                })
                .collect();
        }
        let stock = setup
            .stock
            .body()
            .map(|body| {
                self.cam_path(self.body_component(body.body), &body.occurrence)
                    .map(|path| (body.body, path))
            })
            .transpose()?;
        // What holds the stock is never machined (FX2).
        let mut left_out = self.cam_fixture_paths(setup)?;
        left_out.extend(stock);
        Ok(self
            .instances()
            .into_iter()
            .filter(|i| {
                !left_out
                    .iter()
                    .any(|(body, path)| i.body == *body && i.path == *path)
            })
            .map(|i| (i.body, i.transform, OccurrencePath(i.path)))
            .collect())
    }

    /// The placed bodies' bounding boxes in the axes of `axes` (its origin
    /// the model's).
    fn cam_box(
        &self,
        bodies: &[(BodyUid, Transform)],
        axes: &WorkFrame,
    ) -> Option<([f64; 3], [f64; 3])> {
        let mut found: Option<([f64; 3], [f64; 3])> = None;
        for (body, placement) in bodies {
            let Some(shape) = self.body_shape(*body) else {
                continue;
            };
            let Ok(Some(bounds)) = self.kernel().bounding_box(shape) else {
                continue;
            };
            for corner in bounds.corners() {
                let w = axes.to_work(placement.apply_point(corner));
                let (lo, hi) = found.get_or_insert((w, w));
                let low: [f64; 3] = std::array::from_fn(|k| lo[k].min(w[k]));
                let high: [f64; 3] = std::array::from_fn(|k| hi[k].max(w[k]));
                *lo = low;
                *hi = high;
            }
        }
        found
    }

    /// A setup's work coordinates and stock at the marker.
    fn cam_setup_frame(&self, setup: &CamSetup) -> Result<SetupFrame, String> {
        let params = self.parameters();
        // A fixture that is gone would go unchecked (FX2): refused.
        self.cam_fixture_paths(setup)?;
        // A lathe's setup keeps its own axes (mitcad#3012).
        let on_lathe = self.cam_on_lathe(setup);
        if on_lathe && setup.wcs.mill_axes_set() {
            return Err(LATHE_AXES.to_owned());
        }
        // The work axes by the orientation, picks and flips (mitcad#3012):
        // the same frame for the stock, the work zero and the moves.
        let [x, y, z] = self.cam_work_axes(&setup.wcs)?;
        let axes = WorkFrame {
            origin: [0.0; 3],
            x,
            y,
            z,
        };
        let parts = self.cam_box(&self.cam_setup_bodies(setup)?, &axes);
        // A nest's sheet (mitcad#3362): its stock's box as thick as the job.
        let nest = self.cam_nest_sheet(setup)?;
        let sheet_box = nest.map(|at| self.cam_nest_stock_box(at, &axes));
        let (min, max) = match &setup.stock {
            _ if sheet_box.is_some() => sheet_box.unwrap_or_default(),
            Stock::AroundBodies { side, top, bottom } => {
                let (lo, hi) =
                    parts.ok_or_else(|| "The setup has no bodies to machine.".to_owned())?;
                let side = side.evaluate(params, ValueKind::Length)?;
                let top = top.evaluate(params, ValueKind::Length)?;
                let bottom = bottom.evaluate(params, ValueKind::Length)?;
                (
                    [lo[0] - side, lo[1] - side, lo[2] - bottom],
                    [hi[0] + side, hi[1] + side, hi[2] + top],
                )
            }
            Stock::Body { body, occurrence } => {
                let placed = self.cam_body_placed(&CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                })?;
                self.cam_box(&[placed], &axes).ok_or_else(|| {
                    "The stock body is not in the design at the timeline marker.".to_owned()
                })?
            }
            // A bought size (idea I6a): the bodies' box centred across, its
            // top `top` under the stock's top; the bodies must fit in it.
            Stock::Fixed {
                x,
                y,
                z,
                top,
                x_offset,
                y_offset,
            } => {
                let (lo, hi) =
                    parts.ok_or_else(|| "The setup has no bodies to machine.".to_owned())?;
                let size = [
                    x.evaluate(params, ValueKind::Length)?,
                    y.evaluate(params, ValueKind::Length)?,
                    z.evaluate(params, ValueKind::Length)?,
                ];
                let top = top.evaluate(params, ValueKind::Length)?;
                if size.iter().any(|v| !(v.is_finite() && *v > 0.0)) || !top.is_finite() {
                    return Err("The stock's size must be more than zero.".to_owned());
                }
                let shift = [
                    x_offset.evaluate(params, ValueKind::Length)?,
                    y_offset.evaluate(params, ValueKind::Length)?,
                ];
                if shift.iter().any(|v| !v.is_finite()) {
                    return Err("The stock's X and Y Offset must be numbers.".to_owned());
                }
                let mid = [
                    (lo[0] + hi[0]) / 2.0 + shift[0],
                    (lo[1] + hi[1]) / 2.0 + shift[1],
                ];
                let stock_top = hi[2] + top;
                let min = [
                    mid[0] - size[0] / 2.0,
                    mid[1] - size[1] / 2.0,
                    stock_top - size[2],
                ];
                let max = [mid[0] + size[0] / 2.0, mid[1] + size[1] / 2.0, stock_top];
                if top < -1e-9 {
                    return Err(
                        "The stock's Top Offset must be 0 or more: the bodies stand under its top."
                            .to_owned(),
                    );
                }
                // What the bodies need: their size, and on Z the offset too.
                let need = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2] + top];
                let short: Vec<String> = ["X", "Y", "Z"]
                    .iter()
                    .zip(need.iter().zip(size.iter()))
                    .filter(|(_, (need, size))| **size + 1e-6 < **need)
                    .map(|(axis, (need, _))| format!("{axis} {}", (need * 1000.0).ceil() / 1000.0))
                    .collect();
                if !short.is_empty() {
                    return Err(format!(
                        "The bodies do not fit in the {} x {} x {} stock: it needs at least {}.",
                        (size[0] * 1000.0).round() / 1000.0,
                        (size[1] * 1000.0).round() / 1000.0,
                        (size[2] * 1000.0).round() / 1000.0,
                        short.join(", ")
                    ));
                }
                // Big enough, but moved so the bodies stick out a side.
                let out: Vec<String> = ["X", "Y"]
                    .iter()
                    .enumerate()
                    .filter_map(|(k, axis)| {
                        let over = (min[k] - lo[k]).max(hi[k] - max[k]);
                        (over > 1e-6)
                            .then(|| format!("{axis} by {}", (over * 1000.0).ceil() / 1000.0))
                    })
                    .collect();
                if !out.is_empty() {
                    return Err(format!(
                        "The stock's offset leaves the bodies sticking out of it: {}. Make the offset smaller.",
                        out.join(", ")
                    ));
                }
                (min, max)
            }
        };
        if (0..3).any(|k| max[k] - min[k] <= 1e-9) {
            return Err("The stock is empty: give it margins or a body.".to_owned());
        }
        // A lathe setup's own work zeros (mitcad#2761) are refused on a
        // mill. On a lathe this frame only keys its operations' fingerprints
        // (the turning has its own, `turn_frame`): the stock's top middle,
        // or the picked face's or plane's origin, so a change of the stock
        // or of the plane still counts.
        let origin = match &setup.wcs.origin {
            WcsOrigin::Stock { corner } => corner.of(min, max),
            WcsOrigin::Model { corner } => match parts {
                Some((lo, hi)) => corner.of(lo, hi),
                None => return Err("A model box point needs bodies to machine.".to_owned()),
            },
            WcsOrigin::Point { at, occurrence } => match self.cam_point(at, occurrence) {
                Ok(point) => axes.to_work(point),
                Err(e) => match self.cam_plane_origin(at, occurrence) {
                    Some(Ok(_)) if !on_lathe => return Err(LATHE_FACE_ZERO_ON_MILL.to_owned()),
                    Some(Ok(point)) => axes.to_work(point),
                    Some(Err(placement)) => return Err(placement),
                    None => return Err(e),
                },
            },
            WcsOrigin::PartFront | WcsOrigin::StockFront | WcsOrigin::PartBack => {
                if !on_lathe {
                    return Err(LATHE_ZERO_ON_MILL.to_owned());
                }
                StockPoint::TOP_CENTER.of(min, max)
            }
        };
        let frame = WorkFrame {
            origin: axes.to_model(origin),
            ..axes
        };
        let stock_min = sub(min, origin);
        let stock_max = sub(max, origin);
        let bodies_top = parts.map_or(stock_max[2], |(_, hi)| hi[2] - origin[2]);
        let model_box = parts.map(|(lo, hi)| (sub(lo, origin), sub(hi, origin)));
        let safe_z = stock_max[2] + setup.safe_height.evaluate(params, ValueKind::Length)?;
        Ok(SetupFrame {
            frame,
            stock_min,
            stock_max,
            bodies_top,
            model_box,
            safe_z,
            nest,
        })
    }

    /// The segments of the kernel's curves in the work plane, the curves
    /// in their component's coordinates placed by `placement`.
    fn cam_curve_segments(
        curves: &[crate::Curve3],
        placement: &Transform,
        frame: &WorkFrame,
    ) -> Vec<Seg> {
        curves
            .iter()
            .filter_map(outline::piece_of_curve)
            .flat_map(|piece| outline::work_segments(&piece.placed(placement), frame))
            .collect()
    }

    /// An operation's inputs as outlines and points in the work plane.
    fn cam_outlines(&self, op: &CamOperation, sf: &SetupFrame) -> Result<Outlines, String> {
        let mut out = Outlines::default();
        // A 3-axis operation's Boundary faces as the area they cover seen
        // from above (mitcad#5415), when one is not planar and level.
        let seen_from_above = self.cam_faces_seen_from_above(op, sf)?;
        let mut covered: Vec<covered_faces::WorkTriangle> = Vec::new();
        let mut face_meshes = covered_faces::FaceMeshCache::new();
        for input in &op.inputs {
            // Where the occurrence it was picked in places it, and on a
            // nest's sheet each copy of it there (mitcad#3362).
            let picked = self.cam_input_placement(input)?;
            for moved in self.cam_nest_moves(sf, input)? {
                let placement = moved.after(&picked);
                match input {
                    CamInput::Stock => {
                        let c = Contour::rectangle(
                            [sf.stock_min[0], sf.stock_min[1]],
                            [sf.stock_max[0], sf.stock_max[1]],
                        );
                        out.add_loops(vec![c], sf.stock_max[2]);
                    }
                    CamInput::Face { body, face, .. } if seen_from_above => {
                        covered.extend(self.cam_face_triangles(
                            *body,
                            face,
                            &placement,
                            sf,
                            &mut face_meshes,
                        )?);
                    }
                    CamInput::Face { body, face, .. } => {
                        let (loops, z) = self.cam_face_loops(*body, face, &placement, sf)?;
                        out.add_loops(loops, z);
                    }
                    CamInput::Region { sketch, region, .. } => {
                        let (frame, profile) =
                            self.profile_region(*sketch, region).ok_or_else(|| {
                                "A sketch profile of the operation is gone.".to_owned()
                            })?;
                        let mut segs = Vec::new();
                        for profile_loop in &profile.loops {
                            for segment in &profile_loop.segments {
                                let piece = outline::piece_of_segment(&segment.geometry, &frame)?
                                    .placed(&placement);
                                segs.extend(outline::work_segments(&piece, &sf.frame));
                            }
                        }
                        let (loops, z) = level_loops(
                            outline::chains(segs),
                            "A sketch profile of the operation is not level with the work plane.",
                        )?;
                        out.add_loops(loops, z);
                    }
                    CamInput::Edges { body, edges, .. } => {
                        let shape = self.body_shape(*body).ok_or_else(|| GONE_BODY.to_owned())?;
                        let mut curves = Vec::new();
                        for edge in edges {
                            let found = self
                                .kernel()
                                .curves_of(shape, &TopoName::Edge(edge.clone()))
                                .unwrap_or_default();
                            if found.is_empty() {
                                return Err("An edge of the operation is gone.".to_owned());
                            }
                            curves.extend(found);
                        }
                        let segs = Self::cam_curve_segments(&curves, &placement, &sf.frame);
                        for chain in outline::chains(segs) {
                            // A 2D Chamfer follows a sloped edge chain
                            // (mitcad#4157); the other operations work
                            // from level outlines.
                            if !chain.level {
                                if !matches!(op.kind, OperationKind::Chamfer2d { .. }) {
                                    return Err(
                                        "Edges of the operation are not level with the work plane."
                                            .to_owned(),
                                    );
                                }
                                if chain.heights.is_empty() {
                                    return Err(
                                        "Edges of the operation meet at different heights: chamfer the edges of each height in an operation of their own."
                                            .to_owned(),
                                    );
                                }
                                out.add_sloped(chain);
                                continue;
                            }
                            out.add_chain(chain);
                        }
                    }
                    CamInput::Curves { sketch, curves, .. } => {
                        let output = self.sketch_output(*sketch).ok_or_else(|| {
                            "A sketch of the operation is gone or failed.".to_owned()
                        })?;
                        let mut segs = Vec::new();
                        for name in curves {
                            let uid = crate::cam::curve_input_uid(name)?;
                            let curve = output.solved.curves.get(&uid).ok_or_else(|| {
                                "A sketch curve of the operation is gone.".to_owned()
                            })?;
                            let piece = outline::piece_of_sketch_curve(curve, &output.frame)
                                .placed(&placement);
                            segs.extend(outline::work_segments(&piece, &sf.frame));
                        }
                        let chains = outline::chains(segs);
                        if chains.iter().any(|chain| !chain.level) {
                            return Err(
                                "Sketch curves of the operation are not level with the work plane."
                                    .to_owned(),
                            );
                        }
                        // A Pocket's or a Contour's outlines that cross
                        // themselves or each other are left out, with the
                        // ones nested with them, in words (mitcad#5835).
                        let checked = match op.kind {
                            OperationKind::Pocket | OperationKind::Adaptive { .. } => true,
                            OperationKind::Contour { side } => side != Side::On,
                            _ => false,
                        };
                        let left = if checked {
                            crossing_chains(&chains, &mut out.left_out)
                        } else {
                            BTreeSet::new()
                        };
                        for (i, chain) in chains.into_iter().enumerate() {
                            if !left.contains(&i) {
                                out.add_chain(chain);
                            }
                        }
                    }
                    CamInput::Point { at, occurrence } => {
                        let w = sf
                            .frame
                            .to_work(moved.apply_point(self.cam_point(at, occurrence)?));
                        out.points.push([w[0], w[1]]);
                    }
                    // A body's surfaces, read by the 3-axis operations
                    // (`cam_surface`).
                    CamInput::Body { .. } => {}
                }
            }
        }
        if seen_from_above {
            Self::cam_add_covered(&mut out, &covered)?;
        }
        Ok(out)
    }

    /// The surfaces a 3-axis operation machines, in the work coordinates:
    /// its bodies' meshes (the setup's bodies when it picked none), each
    /// within [`CAM_SURFACE_DEVIATION`] and placed by its occurrence.
    fn cam_surface(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Surface, String> {
        let mut bodies = Vec::new();
        for input in &op.inputs {
            if let CamInput::Body { body, .. } = input {
                // Each copy on a nest's sheet (mitcad#3362).
                let picked = self.cam_input_placement(input)?;
                for moved in self.cam_nest_moves(sf, input)? {
                    bodies.push((*body, moved.after(&picked)));
                }
            }
        }
        if bodies.is_empty() {
            bodies = self.cam_setup_bodies(setup)?;
        }
        let tolerance = MeshTolerance {
            deviation: CAM_SURFACE_DEVIATION,
            angle: 10.0_f64.to_radians(),
            face_triangles: 0,
            max_edge: 0.0,
        };
        let mut mesh = TriMesh::default();
        for (body, placement) in bodies {
            let shape = self.body_shape(body).ok_or_else(|| {
                "A body the operation reads is not in the design at the timeline marker.".to_owned()
            })?;
            let part = self
                .kernel()
                .triangle_mesh(shape, &tolerance)
                .map_err(|_| "A body of the operation cannot be meshed.".to_owned())?;
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend(
                part.vertices
                    .iter()
                    .map(|p| sf.frame.to_work(placement.apply_point(*p))),
            );
            mesh.triangles
                .extend(part.triangles.iter().map(|t| t.map(|i| i + base)));
        }
        Surface::new(&mesh).map_err(|e| e.message)
    }

    /// The options of the later operations' entries, tabs and leads, as
    /// the engine's operations read them: `entry` `{kind, angle (degrees),
    /// radius}`, `tabs` `{layout, width, height}`, `lead` `{radius}`.
    /// A helix without a radius turns at a quarter of the tool's
    /// diameter; tabs are laid out by their spacing when they have one,
    /// else by their count.
    fn cam_engine_options(
        &self,
        op: &CamOperation,
        diameter: f64,
    ) -> Result<Map<String, Value>, String> {
        let params = self.parameters();
        let length = |v: &CamValue| v.evaluate(params, ValueKind::Length);
        let angle = |v: &CamValue| v.evaluate(params, ValueKind::Angle);
        let mut out = Map::new();
        match &op.entry {
            None => {}
            Some(Entry::Plunge) => {
                out.insert("entry".to_owned(), json!({"kind": "plunge"}));
            }
            Some(Entry::Ramp { angle: a }) => {
                out.insert(
                    "entry".to_owned(),
                    json!({"kind": "ramp", "angle": angle(a)?}),
                );
            }
            Some(Entry::Helix {
                radius,
                angle: a,
                diameter: helix_diameter,
            }) => {
                // Helical Ramp Diameter, else the radius.
                let radius = match helix_diameter {
                    Some(d) => Some(length(d)? / 2.0),
                    None => radius.as_ref().map(length).transpose()?,
                }
                .unwrap_or_else(|| default_helix_radius(diameter).value);
                out.insert(
                    "entry".to_owned(),
                    json!({"kind": "helix", "angle": angle(a)?, "radius": radius}),
                );
            }
        }
        if let Some(tabs) = &op.tabs {
            // By their spacing along each outline (GitHub #1770), else by
            // their count.
            let layout = match &tabs.spacing {
                Some(spacing) => json!({"by": "spacing", "spacing": length(spacing)?}),
                None => json!({"by": "count", "count": tabs.count.unwrap_or(1)}),
            };
            out.insert(
                "tabs".to_owned(),
                json!({"layout": layout,
                       "width": length(&tabs.width)?, "height": length(&tabs.height)?}),
            );
        }
        let lead_json = |lead: &crate::cam::Lead| -> Result<Value, String> {
            let mut value = json!({"radius": length(&lead.radius)?});
            if let Some(linear) = &lead.linear {
                value["length"] = json!(length(linear)?);
            }
            if !lead.kind.is_arc() {
                value["kind"] = json!(lead.kind);
            }
            Ok(value)
        };
        if let Some(lead) = &op.lead {
            out.insert("lead".to_owned(), lead_json(lead)?);
            if let Some(lead_out) = &op.lead_out {
                out.insert("lead_out".to_owned(), lead_json(lead_out)?);
            }
        }
        if let Some(extension) = &op.tangential_extension {
            out.insert("extension".to_owned(), json!(length(extension)?));
        }
        // A Contour's finishing (the Passes heading); left out unused, so
        // that the toolpath is the one made before them.
        if let Some(passes) = &op.finishing_passes {
            out.insert(
                "finishing".to_owned(),
                json!({"passes": passes.count, "stepover": length(&passes.stepover)?}),
            );
        }
        if let Some(feed) = &op.finish_feedrate {
            out.insert("finish_feed".to_owned(), json!(length(feed)?));
        }
        if op.repeat_finishing_pass {
            out.insert("repeat_finishing".to_owned(), json!(true));
        }
        if let Some(overlap) = &op.finishing_overlap {
            out.insert("finishing_overlap".to_owned(), json!(length(overlap)?));
        }
        // A Contour's ramp down the contour (mitcad#3017): the engine's
        // `ramp` `{angle (degrees), max_stepdown, feed}`, left out ones
        // null (the step down, the cutting feed).
        if let (Some(ramp), OperationKind::Contour { .. }) = (&op.contour_ramp, &op.kind) {
            let max_stepdown = ramp.max_stepdown.as_ref().map(length).transpose()?;
            let feed = ramp.feed.as_ref().map(length).transpose()?;
            out.insert(
                "ramp".to_owned(),
                json!({"angle": angle(&ramp.angle)?, "max_stepdown": max_stepdown, "feed": feed}),
            );
        }
        // Its depths (Finishing Stepdowns, Finish Only at Final
        // Depth, Order by Depth); left out unused, as the finishing.
        if let Some(stepdowns) = &op.finishing_stepdowns {
            out.insert(
                "finishing_stepdowns".to_owned(),
                json!({"count": stepdowns.count, "stepdown": length(&stepdowns.stepdown)?}),
            );
        }
        if op.finish_only_at_final_depth {
            out.insert("finish_at_final_depth".to_owned(), json!(true));
        }
        if op.order_by_depth {
            out.insert("order_by_depth".to_owned(), json!(true));
        }
        if op.order_by_step {
            out.insert("order_by_step".to_owned(), json!(true));
        }
        Ok(out)
    }

    /// Whether the part lies on the left of an open outline at work height
    /// `z` (else on its right): beside the middle of its longest piece,
    /// just above it, straight down one side meets the setup's bodies at
    /// once (the part) and the other does not (the opening, the waste).
    /// Neither or both: refused in words.
    fn cam_part_on_left(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        c: &Contour,
        z: f64,
    ) -> Result<bool, String> {
        const UNTOLD: &str = "Which side of an open outline the part is on cannot be told: pick edges of the part, or cut it on the line.";
        const STEP: f64 = 0.05;
        let piece = c
            .segments()
            .into_iter()
            .max_by(|a, b| {
                let len = |s: &engine::geom::Segment| {
                    (s.end[0] - s.start[0]).hypot(s.end[1] - s.start[1])
                };
                len(a).total_cmp(&len(b))
            })
            .ok_or_else(|| UNTOLD.to_owned())?;
        // The middle and the direction there (an arc's at its middle).
        let (middle, tangent) = match piece.arc {
            None => (
                [
                    (piece.start[0] + piece.end[0]) / 2.0,
                    (piece.start[1] + piece.end[1]) / 2.0,
                ],
                [piece.end[0] - piece.start[0], piece.end[1] - piece.start[1]],
            ),
            Some((center, ccw)) => {
                let sweep = engine::toolpath::arc_sweep(piece.start, piece.end, center, ccw);
                let a0 = (piece.start[1] - center[1]).atan2(piece.start[0] - center[0]);
                let r = (piece.start[0] - center[0]).hypot(piece.start[1] - center[1]);
                let a = a0 + sweep / 2.0;
                let sign = if sweep >= 0.0 { 1.0 } else { -1.0 };
                (
                    [center[0] + r * a.cos(), center[1] + r * a.sin()],
                    [-sign * a.sin(), sign * a.cos()],
                )
            }
        };
        let length = tangent[0].hypot(tangent[1]);
        if length < 1e-9 {
            return Err(UNTOLD.to_owned());
        }
        let left = [-tangent[1] / length, tangent[0] / length];
        let bodies = self.cam_setup_bodies(setup)?;
        // What straight down from beside the middle on `sign`'s side
        // meets: 0 nothing near (the opening), 1 a floor at the outline's
        // height (a ledge it runs along), 2 material already over it (a
        // wall rising from the outline).
        let part = |sign: f64| -> Result<u8, String> {
            let mut most = 0;
            let x = middle[0] + sign * STEP * left[0];
            let y = middle[1] + sign * STEP * left[1];
            let to_z = sf.stock_min[2] - 1.0;
            for (body, placement) in &bodies {
                let Some(shape) = self.body_shape(*body) else {
                    continue;
                };
                if !placement.is_orthogonal() {
                    return Err(UNTOLD.to_owned());
                }
                let local = |w: [f64; 3]| -> [f64; 3] {
                    let d = mitcad_vec3::sub(sf.frame.to_model(w), placement.translation);
                    let m = &placement.linear;
                    std::array::from_fn(|c| (0..3).map(|r| m[r][c] * d[r]).sum::<f64>())
                };
                let crossings = self
                    .kernel()
                    .segment_crossings(shape, local([x, y, z + STEP]), local([x, y, to_z]))
                    .map_err(|_| UNTOLD.to_owned())?;
                let met = match crossings.first() {
                    Some((_, false)) => 2,
                    Some((t, true)) if z + STEP + t * (to_z - z - STEP) >= z - STEP => 1,
                    _ => 0,
                };
                most = most.max(met);
            }
            Ok(most)
        };
        // The part is the side with more of it: an edge of a top face has
        // the part on one side and nothing on the other, the foot of a wall
        // on a ledge the wall on one side and the ledge the tool runs
        // along on the other.
        let (left_side, right_side) = (part(1.0)?, part(-1.0)?);
        if left_side == right_side {
            return Err(UNTOLD.to_owned());
        }
        Ok(left_side > right_side)
    }

    /// One operation's toolpath with its tool and speeds; `done` the
    /// setup's operations computed before it (a rest machining from
    /// earlier operations takes theirs, computing the others it needs).
    fn cam_compute_operation(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        done: &[Computed],
    ) -> Result<MilledOperation, String> {
        if op.kind.is_turning() {
            return Err("Turning operations need a lathe as the setup's machine.".to_owned());
        }
        #[cfg(any(test, feature = "testing"))]
        crate::cam::count_operation_computed();
        self.cam_compute_with(setup, sf, machine, op, None, done)
    }

    /// The stock as the operations a rest machining follows cut it
    /// (mitcad#2821, [`rest_upstream`]): the setup's stock on a grid an
    /// eighth of the smallest tool's diameter apart (this one's too, at
    /// most [`MAX_NODES`] nodes), their toolpaths cut into it in order by
    /// the stock simulation. None for a bigger tool. Refused when one of
    /// them fails: what it leaves is not known.
    fn cam_rest_stock(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        diameter: f64,
        done: &[Computed],
    ) -> Result<Option<HeightMap>, String> {
        let Some(upstream) = rest_upstream(&self.state.cam, setup, op)? else {
            return Ok(None);
        };
        if machine.machine.lathe.is_some() {
            return Err(
                "Rest machining from earlier operations works on a milling machine: on \
                        a lathe, follow a bigger tool."
                    .to_owned(),
            );
        }
        let chosen = matches!(
            op.kind,
            OperationKind::Rest {
                source: RestSource::Operation { .. },
                ..
            }
        );
        let mut program = Program::new(&setup.name, sf.safe_z);
        for earlier in upstream {
            let computed = done
                .iter()
                .find(|c| c.id == earlier.id)
                .and_then(|c| c.result.clone());
            let result = match computed {
                Some(result) => result,
                None => self.cam_compute_operation(setup, sf, machine, earlier, done),
            };
            let milled = result.map_err(|_| {
                if chosen {
                    "The operation the rest machining follows fails, so the material it leaves \
                     is not known."
                } else {
                    "An earlier operation of the setup fails, so the material it leaves is not \
                     known."
                }
                .to_owned()
            })?;
            program.operations.push(milled.program);
        }
        let finest = sim::finest_step(&program).min((diameter / NODES_ACROSS_TOOL).max(MIN_STEP));
        let initial = self.cam_stock_map(setup, sf, finest, MAX_NODES)?;
        Ok(Some(
            sim::simulate(&program, initial, None, |_, _| {}).stock,
        ))
    }

    /// The outlines of the areas an operation cuts: its own, or for a rest
    /// machining that follows a chosen operation and has no areas of its
    /// own, the chosen operation's (mitcad#2821); `true` with those. The
    /// toolpath ([`Self::cam_compute_with`]) and the panels' Auto values
    /// (`cam_operation_auto`, mitcad#2915) both take them from here.
    /// Refused as the rest machining is when the chosen operation cannot
    /// be followed ([`rest_upstream`]).
    fn cam_area_outlines(
        &self,
        setup: &CamSetup,
        op: &CamOperation,
        sf: &SetupFrame,
    ) -> Result<(Outlines, bool), String> {
        let follows_chosen = op.inputs.is_empty()
            && matches!(
                op.kind,
                OperationKind::Rest {
                    source: RestSource::Operation { operation: Some(_) },
                    ..
                }
            );
        if follows_chosen
            && let Some(chosen) = rest_upstream(&self.state.cam, setup, op)?
                .and_then(|upstream| upstream.first().copied())
        {
            return Ok((self.cam_outlines(chosen, sf)?, true));
        }
        Ok((self.cam_outlines(op, sf)?, false))
    }

    /// A 2D Chamfer's Chamfer Width, Chamfer Tip Offset and Chamfer
    /// Clearance, the left out ones by default: 0.5 mm wide, the tip 0.5 mm
    /// below a sharp tip's chamfer (0 below a flat tip's), no clearance.
    pub(super) fn cam_chamfer_values(
        &self,
        op: &CamOperation,
        tool: &engine::tool::Tool,
    ) -> Result<(f64, f64, f64), String> {
        let OperationKind::Chamfer2d {
            width,
            tip_offset,
            clearance,
            ..
        } = &op.kind
        else {
            return Err("The operation is not a 2D Chamfer.".to_owned());
        };
        let sharp = !matches!(tool.shape, engine::tool::ToolShape::VBit { tip_diameter, .. } if tip_diameter > 0.0);
        let width = self
            .cam_value(width, ValueKind::Length)?
            .unwrap_or(CHAMFER_WIDTH);
        let tip_offset = self
            .cam_value(tip_offset, ValueKind::Length)?
            .unwrap_or(if sharp { CHAMFER_TIP_OFFSET } else { 0.0 });
        let clearance = self.cam_value(clearance, ValueKind::Length)?.unwrap_or(0.0);
        Ok((width, tip_offset, clearance))
    }

    /// An operation's top, clearance and retract heights ([`OpLevels`]).
    fn cam_op_levels(&self, op: &CamOperation, sf: &SetupFrame) -> Result<OpLevels, String> {
        let top = self
            .cam_value(&op.depths.top, ValueKind::Length)?
            .unwrap_or(sf.stock_max[2]);
        let clearance = self
            .cam_value(&op.heights.clearance, ValueKind::Length)?
            .unwrap_or(sf.safe_z);
        let retract = self
            .cam_value(&op.heights.retract, ValueKind::Length)?
            .unwrap_or((top + RETRACT_ABOVE_TOP).min(clearance));
        let feed = self.cam_value(&op.heights.feed, ValueKind::Length)?;
        Ok(OpLevels {
            top,
            clearance,
            retract,
            feed,
        })
    }

    /// An operation's toolpath from its outlines (those of its inputs when
    /// none are given: a live tool on a lathe's diameter gives its own,
    /// mitcad#2067); `done` as [`Self::cam_compute_operation`] has it.
    fn cam_compute_with(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        outlines: Option<Outlines>,
        done: &[Computed],
    ) -> Result<MilledOperation, String> {
        use ValueKind::{Length, Number};
        let tool = machine.tools.get(op.tool).ok_or_else(|| {
            "The operation's tool is not in the machine's tool library.".to_owned()
        })?;
        // Router Edge milling cuts with the Router Edge's own router bit,
        // shaped ones too (mitcad#2604, step 7).
        let engine_tool = match op.kind {
            OperationKind::RouterEdge { .. } => tool.engine_router()?,
            _ => tool.engine()?,
        };
        let defaults = tool.speeds_for(setup.stock_material);
        let rpm = match self.cam_value(&op.cutting.spindle_rpm, Number)? {
            Some(v) => v,
            None => defaults.map(|c| c.spindle_rpm).ok_or_else(|| {
                "Set the operation's spindle speed: its tool has none.".to_owned()
            })?,
        };
        let plunge = match self.cam_value(&op.cutting.plunge_feed, Length)? {
            Some(v) => v,
            None => defaults
                .map(|c| c.plunge_feed)
                .ok_or_else(|| "Set the operation's plunge feed: its tool has none.".to_owned())?,
        };
        // A drilling drills at its plunge feed and its panel hides the
        // feed: without one it takes the plunge feed (user's bug
        // 2026-12-14: a Spot with speed and plunge feed refused).
        let drilling = matches!(op.kind, OperationKind::Drill { .. });
        let feed = match self.cam_value(&op.cutting.feed, Length)? {
            Some(v) => v,
            None => match defaults.map(|c| c.feed) {
                Some(v) => v,
                None if drilling => plunge,
                None => return Err("Set the operation's feed: its tool has none.".to_owned()),
            },
        };
        // A rest machining from earlier operations: the stock as they cut
        // it (mitcad#2821); one following a chosen operation without
        // areas of its own cleans up that operation's.
        let rest_stock = match op.kind {
            OperationKind::Rest { .. } => {
                self.cam_rest_stock(setup, sf, machine, op, tool.diameter, done)?
            }
            _ => None,
        };
        let outlines = match outlines {
            Some(outlines) => outlines,
            None => self.cam_area_outlines(setup, op, sf)?.0,
        };
        let OpLevels {
            top,
            clearance,
            retract,
            feed: feed_height,
        } = self.cam_op_levels(op, sf)?;
        let stepover = self.cam_value(&op.stepover, Length)?;
        let stock_to_leave = self.cam_value(&op.stock_to_leave, Length)?.unwrap_or(0.0);
        let step_down = self
            .cam_value(&op.depths.step_down, Length)?
            .unwrap_or_else(|| default_step_down(&op.kind, tool).value);
        let bottom_given = self.cam_value(&op.depths.bottom, Length)?;
        let mut heights = json!({"clearance": clearance, "retract": retract});
        // Feed Height (LK4a), not for Drill (its retract is the cycle's R
        // plane): only when set, so that the engine's input is as before.
        if let Some(f) = feed_height
            && !matches!(op.kind, OperationKind::Drill { .. })
        {
            heights["feed"] = json!(f);
        }
        let cutting = json!({"spindle_rpm": rpm, "feed": feed, "plunge_feed": plunge});
        let depths = |bottom: f64| json!({"top": top, "bottom": bottom, "step_down": step_down});
        // Axial (floor) Stock to Leave: the bottom raised by it; left out,
        // the bottom as it is.
        let axial = self.cam_value(&op.axial_stock_to_leave, Length)?;
        if axial.is_some_and(|a| !(a.is_finite() && a >= 0.0)) {
            return Err("The Axial (floor) Stock to Leave must be zero or more.".to_owned());
        }
        let floor = |bottom: f64| -> Result<f64, String> {
            let Some(a) = axial else {
                return Ok(bottom);
            };
            if bottom + a >= top - 1e-9 {
                return Err(
                    "The Axial (floor) Stock to Leave leaves nothing to cut: it reaches the top."
                        .to_owned(),
                );
            }
            Ok(bottom + a)
        };
        let mut extra = self.cam_engine_options(op, tool.diameter)?;
        // A Contour's or 2D Chamfer's Entry Positions (LK5a), in the work
        // plane.
        if matches!(
            op.kind,
            OperationKind::Contour { .. } | OperationKind::Chamfer2d { .. }
        ) && !op.entry_positions.is_empty()
        {
            let mut points = Vec::new();
            for input in &op.entry_positions {
                let CamInput::Point { at, occurrence } = input else {
                    return Err(
                        "An entry position is a point: pick a vertex or a sketch point.".to_owned(),
                    );
                };
                let w = sf.frame.to_work(self.cam_point(at, occurrence)?);
                points.push([w[0], w[1]]);
            }
            extra.insert("entry_points".to_owned(), json!(points));
        }
        let mut resolved_bottom = None;
        // The picked outlines left out, in words (mitcad#5835), first.
        let mut notes: Vec<String> = outlines.left_out.clone();
        let on_mill = machine.machine.lathe.is_none();
        let mut resolve_bottom =
            |from_selection: &dyn Fn() -> Result<ResolvedBottom, String>| -> Result<f64, String> {
                if !on_mill {
                    return Ok(bottom_given.unwrap_or(sf.stock_min[2]));
                }
                let resolution = mill_bottom(op, sf, bottom_given, from_selection)?;
                resolved_bottom = Some(resolution);
                Ok(resolution.z)
            };
        let toolpath = match &op.kind {
            OperationKind::Facing { rows, one_way } => {
                let (min, max) = outlines.extent.unwrap_or((
                    [sf.stock_min[0], sf.stock_min[1]],
                    [sf.stock_max[0], sf.stock_max[1]],
                ));
                let bottom = match bottom_given.or_else(|| facing_auto_bottom(sf, top)) {
                    Some(bottom) => bottom,
                    None => {
                        return Err(
                            "Nothing to face: set the facing's bottom below the stock's top."
                                .to_owned(),
                        );
                    }
                };
                // Along the long side: along Y when the area is deeper in Y
                // than it is wide in X (idea I2).
                let along_y = match rows {
                    crate::cam::FacingRows::AlongX => false,
                    crate::cam::FacingRows::AlongY => true,
                    crate::cam::FacingRows::LongSide => {
                        (max[1] - min[1]).abs() > (max[0] - min[0]).abs() + 1e-9
                    }
                };
                run::<FaceOp>(
                    json!({"min": min, "max": max, "depths": depths(bottom), "heights": heights,
                           "stepover": stepover, "cutting": cutting,
                           "along_y": along_y, "one_way": one_way}),
                    &extra,
                    |o| engine::ops::face(o, &engine_tool),
                )?
            }
            OperationKind::Contour { side } => {
                let source = contour_outlines(&outlines, *side);
                if source.is_empty() {
                    // Every outline picked was left out (mitcad#5835): why.
                    if let Some(why) = outlines.left_out.first() {
                        return Err(why.clone());
                    }
                    return Err(NO_OUTLINES.to_owned());
                }
                // Each outline's own side where some are flipped
                // (mitcad#3018).
                let sides = contour_sides(op, *side, source.len())?;
                // Beside the line an open outline runs with the part on its
                // left (the engine's rule), as the part lies beside it,
                // whichever side it is cut on (mitcad#3016).
                let mut contours: Vec<Contour> = Vec::new();
                for (c, z) in source {
                    let keep =
                        c.closed || *side == Side::On || self.cam_part_on_left(setup, sf, c, *z)?;
                    contours.push(if keep { c.clone() } else { c.reversed() });
                }
                let bottom =
                    resolve_bottom(&|| self.cam_contour_bottom(op, sf, source, *side, top))?;
                let bottom = floor(bottom)?;
                // The leads and the extension beside an open outline cut
                // outside are checked against the part's bodies at the
                // cut's depths (mitcad#3079), a refusal with its place.
                let part = self.cam_contour_part(
                    setup,
                    sf,
                    op,
                    *side,
                    source,
                    engine::ops::Depths {
                        top,
                        bottom,
                        step_down,
                    },
                )?;
                run_placed::<ContourOp>(
                    json!({"contours": contours, "side": side, "sides": sides,
                           "direction": op.direction,
                           "depths": depths(bottom), "heights": heights,
                           "stock_to_leave": stock_to_leave, "cutting": cutting}),
                    &extra,
                    Some(&sf.frame),
                    |o| {
                        notes.extend(
                            engine::ops::unused_entry_positions(o)
                                .into_iter()
                                .map(|(_, why)| why.to_owned()),
                        );
                        engine::ops::contour_with_part(o, &engine_tool, &part)
                    },
                )?
            }
            OperationKind::Chamfer2d { side, .. } => {
                if *side == Side::On {
                    return Err("A 2D Chamfer is cut outside or inside its edges.".to_owned());
                }
                let source = contour_outlines(&outlines, *side);
                if source.is_empty() {
                    return Err(NO_OUTLINES.to_owned());
                }
                // Each edge at its own height, on its own side (flipped
                // outlines as a Contour's); an open one with the part on its
                // left.
                let sides = contour_sides(op, *side, source.len())?;
                let mut edges = Vec::new();
                for (k, (c, z)) in source.iter().enumerate() {
                    let side = sides.get(k).copied().unwrap_or(*side);
                    // A sloped edge chain (mitcad#4157): its heights with
                    // it, its part side looked for halfway along it, and
                    // its top the highest.
                    if let Some(heights) = outlines.sloped_heights(k) {
                        let middle = middle_height(c, heights);
                        let keep = c.closed || self.cam_part_on_left(setup, sf, c, middle)?;
                        let mut heights = heights.to_vec();
                        let top = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                        let contour = if keep {
                            c.clone()
                        } else {
                            heights.reverse();
                            c.reversed()
                        };
                        edges.push(json!({"contour": contour, "top": top, "side": side,
                                          "heights": heights}));
                        continue;
                    }
                    let keep = c.closed || self.cam_part_on_left(setup, sf, c, *z)?;
                    edges.push(json!({
                        "contour": if keep { c.clone() } else { c.reversed() },
                        "top": z,
                        "side": side,
                    }));
                }
                let (width, tip_offset, clearance) = self.cam_chamfer_values(op, &engine_tool)?;
                let value = json!({"edges": edges, "direction": op.direction,
                                   "heights": heights, "cutting": cutting, "width": width,
                                   "tip_offset": tip_offset, "clearance": clearance});
                // The cone and the shank are checked against the setup's
                // bodies cut at the heights the chamfer asks for.
                let probe: engine::ops::ChamferOp = read(value.clone(), &extra)?;
                let at = engine::ops::chamfer_check_heights(&probe, &engine_tool)
                    .map_err(|e| e.message)?;
                let part = self.cam_part_sections(setup, sf, &at, CHAMFER_UNCUT)?;
                run_placed::<engine::ops::ChamferOp>(value, &extra, Some(&sf.frame), |o| {
                    notes.extend(
                        engine::ops::unused_chamfer_entry_positions(o)
                            .into_iter()
                            .map(|(_, why)| why.to_owned()),
                    );
                    engine::ops::chamfer(o, &engine_tool, &part)
                })?
            }
            OperationKind::Pocket | OperationKind::Adaptive { .. } | OperationKind::Rest { .. } => {
                // Open chains of edges or sketch curves: open pockets, open
                // between their ends (a Pocket's or Adaptive Clearing's,
                // with Stock Contours).
                let open_chains: Vec<(Contour, f64)> = outlines
                    .contours
                    .iter()
                    .filter(|(c, _)| !c.closed)
                    .cloned()
                    .collect();
                if !open_chains.is_empty() {
                    if !matches!(
                        op.kind,
                        OperationKind::Pocket | OperationKind::Adaptive { .. }
                    ) {
                        return Err(
                            "Rest Machining clears closed areas: pick faces, sketch profiles or closed chains."
                                .to_owned(),
                        );
                    }
                    if !op.stock_contours {
                        if outlines.regions.is_empty() {
                            return Err(
                                "An open chain of edges or sketch curves is an open pocket, cleared from outside the stock: tick Stock Contours."
                                    .to_owned(),
                            );
                        }
                        // The closed areas are cleared, the open chains
                        // left out in words (mitcad#5835).
                        notes.push(OPEN_LEFT_OUT.to_owned());
                    }
                }
                let open_chains = if op.stock_contours {
                    open_chains
                } else {
                    Vec::new()
                };
                if outlines.regions.is_empty() && open_chains.is_empty() {
                    // Every outline picked was left out (mitcad#5835): why.
                    if let Some(why) = outlines.left_out.first() {
                        return Err(why.clone());
                    }
                    return Err(
                        "The operation has no region to clear: pick faces or sketch profiles."
                            .to_owned(),
                    );
                }
                let stock_offset = self.cam_value(&op.stock_offset, Length)?;
                let mut all = Toolpath::default();
                // A Pocket's Order by Depth: its pockets gathered and cut
                // level by level after the loop.
                let mut by_depth: Vec<PocketOp> = Vec::new();
                // A Pocket's Stock Contours: the islands of every picked
                // area in one region, cleared round out to the stock.
                let bottom_of = |z: f64| -> Result<f64, String> {
                    match bottom_given.or_else(|| region_auto_bottom(z, top)) {
                        Some(bottom) => floor(bottom),
                        None => Err("The operation has no depth: set its bottom.".to_owned()),
                    }
                };
                let areas: Vec<(Region, f64, bool)> = if matches!(
                    op.kind,
                    OperationKind::Pocket | OperationKind::Adaptive { .. }
                ) && op.stock_contours
                {
                    self.stock_contours_areas(
                        setup,
                        sf,
                        &outlines.regions,
                        &open_chains,
                        &bottom_of,
                        tool.diameter / 2.0 + stock_offset.unwrap_or(0.0),
                        op.extension_method.unwrap_or_default(),
                    )?
                    .into_iter()
                    .map(|a| (a.region, a.z, a.open))
                    .collect()
                } else {
                    outlines
                        .regions
                        .iter()
                        .map(|(r, z)| (r.clone(), *z, false))
                        .collect()
                };
                for (region, z, stock_contours) in &areas {
                    let (z, stock_contours) = (*z, *stock_contours);
                    let bottom = bottom_of(z)?;
                    // The stepover only spaces a pocket's offset loops:
                    // adaptive clearing and rest machining have none, and
                    // one an older design saved with them is not used
                    // (mitcad#2824).
                    let value = json!({"region": region,
                                       "direction": op.direction, "depths": depths(bottom),
                                       "heights": heights, "stock_to_leave": stock_to_leave,
                                       "cutting": cutting});
                    let mut value = value;
                    if stock_contours {
                        value["stock_contours"] = json!([
                            [sf.stock_min[0], sf.stock_min[1]],
                            [sf.stock_max[0], sf.stock_max[1]]
                        ]);
                        if let Some(offset) = stock_offset {
                            value["stock_offset"] = json!(offset);
                        }
                    }
                    let path = match &op.kind {
                        OperationKind::Pocket if op.order_by_depth => {
                            let mut value = value;
                            value["stepover"] = json!(stepover);
                            by_depth.push(read::<PocketOp>(value, &extra)?);
                            Toolpath::default()
                        }
                        // A refusal about a place (Stock Contours with no
                        // way in from outside the stock) shows it.
                        OperationKind::Pocket => {
                            let mut value = value;
                            value["stepover"] = json!(stepover);
                            run_placed::<PocketOp>(value, &extra, Some(&sf.frame), |o| {
                                engine::ops::pocket(o, &engine_tool)
                            })?
                        }
                        // Adaptive clearing is the engine's pocket with its
                        // `adaptive` option (phase 2, part b): its maximum
                        // engagement, the engine's 45 degrees when left out
                        // (mitcad#2824).
                        OperationKind::Adaptive {
                            max_engagement,
                            optimal_load,
                            transition_type,
                            min_cutting_radius,
                            no_engagement_feed,
                            lift_height,
                            both_ways,
                            min_ramp_diameter,
                            max_ramp_stepdown,
                            ramp_clearance,
                        } => {
                            let mut value = value;
                            let mut adaptive = json!({});
                            if let Some(degrees) =
                                self.cam_value(max_engagement, ValueKind::Angle)?
                            {
                                adaptive["max_engagement"] = json!(degrees);
                            }
                            // Optimal Load: the width of a straight
                            // cut, so the arc `acos(1 - 2 load / D)`.
                            if let Some(load) = self.cam_value(optimal_load, ValueKind::Length)? {
                                let cos = 1.0 - 2.0 * load / tool.diameter;
                                if !(load > 0.0 && cos > -1.0 && cos < 1.0) {
                                    return Err(OPTIMAL_LOAD.to_owned());
                                }
                                adaptive["max_engagement"] = json!(cos.acos().to_degrees());
                            }
                            if let Some(transition) = transition_type {
                                adaptive["transition_type"] = json!(transition);
                            }
                            // Minimum Cutting Radius.
                            if let Some(mm) =
                                self.cam_value(min_cutting_radius, ValueKind::Length)?
                            {
                                adaptive["min_cutting_radius"] = json!(mm);
                            }
                            // No-Engagement Feedrate.
                            if let Some(feed) =
                                self.cam_value(no_engagement_feed, ValueKind::Length)?
                            {
                                adaptive["no_engagement_feed"] = json!(feed);
                            }
                            // Lift Height.
                            if let Some(mm) = self.cam_value(lift_height, ValueKind::Length)? {
                                adaptive["lift_height"] = json!(mm);
                            }
                            // Direction "Both Ways".
                            if *both_ways {
                                adaptive["both_ways"] = json!(true);
                            }
                            // Minimum Ramp Diameter.
                            if let Some(mm) =
                                self.cam_value(min_ramp_diameter, ValueKind::Length)?
                            {
                                adaptive["min_ramp_diameter"] = json!(mm);
                            }
                            // Maximum Ramp Stepdown and Ramp
                            // Clearance Height.
                            if let Some(mm) =
                                self.cam_value(max_ramp_stepdown, ValueKind::Length)?
                            {
                                adaptive["max_ramp_stepdown"] = json!(mm);
                            }
                            if let Some(mm) = self.cam_value(ramp_clearance, ValueKind::Length)? {
                                adaptive["ramp_clearance"] = json!(mm);
                            }
                            value["adaptive"] = adaptive;
                            // A refusal about a place (Stock Contours
                            // coming down onto uncut stock) shows it.
                            run_placed::<PocketOp>(value, &extra, Some(&sf.frame), |o| {
                                engine::ops::pocket(o, &engine_tool)
                            })?
                        }
                        // Rest machining from earlier operations: what
                        // their cut left (mitcad#2821).
                        OperationKind::Rest { .. } if rest_stock.is_some() => {
                            let stock = rest_stock.as_ref().expect("the stock");
                            run::<RestStockOp>(value, &extra, |o| {
                                engine::ops::rest_from_stock(o, stock, &engine_tool)
                            })?
                        }
                        // Rest machining after a bigger tool: the tool by
                        // its number in the machine's tool library, the
                        // stock it left from the operation before that cut
                        // with it.
                        OperationKind::Rest { from_tool, .. } => {
                            let from = from_tool.ok_or_else(|| {
                                "Choose the bigger tool the rest machining follows.".to_owned()
                            })?;
                            let bigger = machine.tools.get(from).ok_or_else(|| {
                                "The bigger tool is not in the machine's tool library.".to_owned()
                            })?;
                            let left = match rest_previous(setup, op) {
                                Some(o) => {
                                    self.cam_value(&o.stock_to_leave, Length)?.unwrap_or(0.0)
                                }
                                None => 0.0,
                            };
                            let mut value = value;
                            value["previous_diameter"] = json!(bigger.diameter);
                            value["previous_stock_to_leave"] = json!(left);
                            run::<RestOp>(value, &extra, |o| engine::ops::rest(o, &engine_tool))?
                        }
                        _ => unreachable!("a clearing operation"),
                    };
                    all.moves.extend(path.moves);
                }
                if !by_depth.is_empty() {
                    // A refusal about a place (a pass that would cut into
                    // an island, mitcad#5747) shows it.
                    let path = engine::ops::pockets_by_depth(&by_depth, &engine_tool)
                        .map_err(|e| placed_refusal(e, Some(&sf.frame)))?;
                    all.moves.extend(path.moves);
                }
                all
            }
            // 3-axis machining of the bodies' surfaces: once per boundary
            // picked, else within the stock's outline (roughing, raster)
            // or round everything (waterline).
            OperationKind::Roughing3d { .. }
            | OperationKind::RasterFinish { .. }
            | OperationKind::WaterlineFinish { .. } => {
                let surface = self.cam_surface(setup, sf, op)?;
                let bottom = bottom_given.unwrap_or(sf.stock_min[2]);
                let boundaries: Vec<Value> = if !outlines.regions.is_empty() {
                    outlines.regions.iter().map(|(r, _)| json!(r)).collect()
                } else if matches!(op.kind, OperationKind::WaterlineFinish { .. }) {
                    vec![Value::Null]
                } else {
                    let stock = Contour::rectangle(
                        [sf.stock_min[0], sf.stock_min[1]],
                        [sf.stock_max[0], sf.stock_max[1]],
                    );
                    vec![json!(Region::new(stock, Vec::new()))]
                };
                let degrees = |v: &Option<CamValue>| self.cam_value(v, ValueKind::Angle);
                let mut all = Toolpath::default();
                for boundary in boundaries {
                    let path = match &op.kind {
                        OperationKind::Roughing3d { adaptive } => {
                            let adaptive = if *adaptive { json!({}) } else { Value::Null };
                            run::<Roughing3dOp>(
                                json!({"boundary": boundary, "stepover": stepover,
                                       "direction": op.direction, "depths": depths(bottom),
                                       "heights": heights, "stock_to_leave": stock_to_leave,
                                       "cutting": cutting, "adaptive": adaptive}),
                                &extra,
                                |o| engine::ops::roughing(o, &surface, &engine_tool),
                            )?
                        }
                        OperationKind::RasterFinish {
                            angle: pass_angle,
                            slope,
                        } => run::<RasterOp>(
                            json!({"boundary": boundary,
                                   "angle": degrees(pass_angle)?.unwrap_or(0.0),
                                   "stepover": stepover, "max_slope": degrees(slope)?,
                                   "top": top, "bottom": bottom, "heights": heights,
                                   "stock_to_leave": stock_to_leave, "cutting": cutting}),
                            &extra,
                            |o| engine::ops::raster(o, &surface, &engine_tool),
                        )?,
                        OperationKind::WaterlineFinish { slope } => run::<WaterlineOp>(
                            json!({"boundary": boundary, "depths": depths(bottom),
                                   "heights": heights, "min_slope": degrees(slope)?,
                                   "stock_to_leave": stock_to_leave,
                                   "direction": op.direction, "cutting": cutting}),
                            &extra,
                            |o| engine::ops::waterline(o, &surface, &engine_tool),
                        )?,
                        _ => unreachable!("a 3-axis operation"),
                    };
                    all.moves.extend(path.moves);
                }
                all
            }
            OperationKind::Drill {
                peck,
                chip_break,
                canned_cycle,
                cycle,
                dwell,
                peck_reduction,
                min_peck,
                tip_through,
                break_through,
                holes: _,
                order,
                oversize_ok: _,
            } => {
                if outlines.points.is_empty() {
                    return Err(
                        "The drilling has no holes: pick points, hole edges or hole faces."
                            .to_owned(),
                    );
                }
                let mut bottom = resolve_bottom(&|| self.cam_drill_bottom(op, sf, top))?;
                // H2a: the cycle and its values (docs/cam.md, "Drilling
                // cycles"); none set, as before.
                // A cycle that only says what peck / chip_break say (the
                // app writes both) is no new thing on a lathe.
                let same_as_flags = match cycle {
                    None => true,
                    Some(DrillCycleType::Drill) => !*peck,
                    Some(DrillCycleType::Peck) => *peck && !*chip_break,
                    Some(DrillCycleType::ChipBreak) => *peck && *chip_break,
                    Some(_) => false,
                };
                let h2a = !same_as_flags
                    || dwell.is_some()
                    || peck_reduction.is_some()
                    || min_peck.is_some()
                    || *tip_through
                    || break_through.is_some();
                if h2a && self.cam_on_lathe(setup) {
                    return Err("Cycle Type, the dwell, the pecking depth reduction and Drill Tip Through Bottom are for mills; on a lathe drill with Peck and Chip Break.".to_owned());
                }
                if *tip_through {
                    bottom -= drill_point_length(tool)
                        + non_negative(
                            self.cam_value(break_through, Length)?,
                            "The break-through depth",
                        )?;
                }
                let kind = match cycle {
                    None => None,
                    Some(DrillCycleType::Auto) => Some(DrillCycleType::auto(
                        matches!(tool.shape, ToolKind::SpotDrill { .. }),
                        top - bottom,
                        tool.diameter,
                    )),
                    Some(other) => Some(*other),
                };
                let dwell_s = non_negative(self.cam_value(dwell, Number)?, "The dwelling period")?;
                let (peck, chip_break, dwell_s) = match kind {
                    None => (*peck, *chip_break, 0.0),
                    Some(DrillCycleType::Peck) => (true, false, 0.0),
                    Some(DrillCycleType::ChipBreak) => (true, true, 0.0),
                    Some(DrillCycleType::Dwell) if dwell_s <= 0.0 => {
                        return Err(
                            "Counterboring dwells at the bottom: give it a Dwelling Period."
                                .to_owned(),
                        );
                    }
                    Some(DrillCycleType::Dwell | DrillCycleType::Spot) => (false, false, dwell_s),
                    Some(DrillCycleType::Drill | DrillCycleType::Auto) => (false, false, 0.0),
                };
                let (reduction, minimum) = if peck {
                    (
                        non_negative(
                            self.cam_value(peck_reduction, Length)?,
                            "The pecking depth reduction",
                        )?,
                        non_negative(
                            self.cam_value(min_peck, Length)?,
                            "The minimum pecking depth",
                        )?,
                    )
                } else {
                    (0.0, 0.0)
                };
                let mut drill = json!({"points": outlines.points, "depths": depths(bottom),
                       "heights": heights, "peck": peck, "chip_break": chip_break,
                       "canned_cycle": canned_cycle,
                       "cutting": cutting});
                // Hole Order (idea I14): only when not nearest first.
                if !order.is_nearest() {
                    drill["order"] = json!(order);
                }
                for (key, value) in [
                    ("dwell", dwell_s),
                    ("peck_reduction", reduction),
                    ("min_peck", minimum),
                ] {
                    if value > 0.0 {
                        drill[key] = json!(value);
                    }
                }
                // B1: from hole to hole along the retract height where
                // the stock and the fixtures leave room (on a mill; when
                // the check can't be made, up to the clearance height as
                // before).
                let hops = if self.cam_on_lathe(setup) {
                    None
                } else {
                    self.cam_drill_hops(setup, sf, machine, op, tool.number, &engine_tool)
                        .ok()
                };
                run::<DrillOp>(drill, &extra, |o| {
                    engine::ops::drill_with(o, &engine_tool, hops.as_ref())
                })?
            }
            // A Router Edge's cut with its own bit (mitcad#2604, step 7):
            // from its face down to its depth, the step down the
            // operation's (by default the bit's cutting length: one pass).
            OperationKind::RouterEdge {
                feature,
                occurrence,
            } => {
                let lines = self.cam_router_paths(*feature, occurrence, sf, tool)?;
                run::<mitcad_cam::ops::RouterOp>(
                    json!({"paths": lines.paths,
                           "depths": {"top": lines.top, "bottom": lines.bottom, "step_down": step_down},
                           "heights": heights, "cutting": cutting, "one_pass": lines.one_pass}),
                    &extra,
                    |o| engine::ops::router_edge(o, &engine_tool),
                )?
            }
            OperationKind::TurnFace
            | OperationKind::TurnRough { .. }
            | OperationKind::TurnFinish { .. }
            | OperationKind::TurnGroove { .. }
            | OperationKind::TurnPartOff { .. }
            | OperationKind::TurnThread { .. } => {
                return Err("Turning operations need a lathe as the setup's machine.".to_owned());
            }
        };
        Ok(MilledOperation {
            program: ProgramOp {
                copy: None,
                name: op.name.clone(),
                tool: engine_tool,
                spindle_rpm: rpm,
                spindle: op.spindle,
                coolant: op.coolant,
                toolpath,
                notes: op.notes.clone(),
            },
            bottom: resolved_bottom,
            notes: {
                notes.dedup();
                notes
            },
        })
    }

    /// An operation's fingerprint (see the module documentation).
    fn cam_fingerprint(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        machine: Option<&CamMachine>,
        op: &CamOperation,
    ) -> u128 {
        // A drilling's Hole Selection (H1b): the holes it finds now are
        // its inputs (a refusal: the rule as it is, computed again).
        let expanded = sf
            .as_ref()
            .ok()
            .and_then(|sf| self.cam_op_with_holes(setup, sf, op).ok());
        let op = expanded.as_deref().unwrap_or(op);
        let mut f = Fingerprint::new("mitcad-cam-operation");
        let mut op_def = op.clone();
        op_def.generated = None;
        op_def.suppressed = false;
        // The eye is display state (S4b).
        op_def.visible = true;
        op_def.name.clear();
        op_def.notes.clear();
        op_def.background = None;
        let mut setup_def = setup.clone();
        setup_def.operations.clear();
        setup_def.name.clear();
        // The eye is display state.
        setup_def.visible = true;
        // The fixtures are only checked (FX2): no toolpath depends on them,
        // but for the bodies machined when the setup names none, and a
        // drilling's hops between holes (B1, below).
        let drilling = matches!(op.kind, OperationKind::Drill { .. });
        if !setup_def.bodies.is_empty() && !drilling {
            setup_def.fixtures.clear();
        }
        // Of the setup's points profiles only the one the operation
        // follows counts (mitcad#2766): editing another leaves it up to
        // date. A finish follows its roughings' own fingerprints (below).
        let followed = op.turning.as_ref().and_then(|t| t.profile);
        if let Some(lathe) = &mut setup_def.lathe {
            lathe.profiles.retain(|p| Some(p.id) == followed);
            // Its rows count, not its name or its eye (display state,
            // mitcad#2767): a rename or the Browser's eye leaves it up to
            // date.
            for profile in &mut lathe.profiles {
                profile.name.clear();
                profile.visible = true;
            }
        }
        let setup_values = setup_def.clone();
        // The values count as the parameters evaluate them (below), not as
        // typed: a parameter's rename rewrites their texts and leaves the
        // toolpath up to date (mitcad#1830).
        for (value, _) in setup_def
            .values_mut()
            .into_iter()
            .chain(op_def.values_mut())
        {
            *value = CamValue::Number(0.0);
        }
        let _ = serde_json::to_writer(&mut f, &(&setup_def, &op_def));
        let tool = machine.and_then(|m| m.tools.get(op.tool));
        // The table is only drawn (FX1): no toolpath depends on it.
        let bare = machine.map(|m| crate::cam::engine::machine::Machine {
            table: None,
            ..m.machine.clone()
        });
        let _ = serde_json::to_writer(&mut f, &(bare.as_ref(), tool));
        let params = self.parameters();
        // A drilling goes from hole to hole along the retract height where
        // the stock and the fixtures leave room for the tool and its
        // holder (B1): their shapes, places and the holder count.
        if drilling {
            let bodies = setup.fixtures.iter().cloned().chain(match &setup.stock {
                Stock::Body { body, occurrence } => Some(CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                }),
                _ => None,
            });
            for b in bodies {
                f.option(self.body_version(b.body), |f, v| {
                    f.u128(v);
                });
                match self.cam_body_placed(&b) {
                    Ok((_, placement)) => {
                        for c in placement
                            .linear
                            .iter()
                            .flatten()
                            .chain(&placement.translation)
                        {
                            f.f64(*c);
                        }
                    }
                    Err(e) => {
                        f.str(&e);
                    }
                }
            }
            if let (Some(m), Some(t)) = (machine, tool) {
                let _ = serde_json::to_writer(&mut f, &self.cam_spindle_model(m, t.number));
            }
        }
        // A rest machining follows the bigger tool and what it left.
        if let OperationKind::Rest {
            from_tool: Some(from),
            source: RestSource::BiggerTool,
        } = op.kind
        {
            let bigger = machine.and_then(|m| m.tools.get(from));
            let left = rest_previous(setup, op).map(|o| {
                o.stock_to_leave
                    .as_ref()
                    .map(|v| v.evaluate(params, ValueKind::Length))
            });
            let _ = serde_json::to_writer(&mut f, &(bigger, left));
        }
        // A rest machining from earlier operations follows what they cut
        // (mitcad#2821): their own fingerprints in order (editing, moving,
        // suppressing or deleting one changes it, as does a source it
        // cannot follow) and the stock body they cut.
        if let OperationKind::Rest { source, .. } = op.kind
            && !source.is_bigger_tool()
        {
            match rest_upstream(&self.state.cam, setup, op) {
                Ok(upstream) => {
                    for earlier in upstream.into_iter().flatten() {
                        f.u128(u128::from(earlier.id));
                        f.u128(self.cam_fingerprint(setup, sf, machine, earlier));
                    }
                }
                Err(e) => {
                    f.str(&e);
                }
            }
            if let Stock::Body { body, occurrence } = &setup.stock {
                f.option(self.body_version(*body), |f, v| {
                    f.u128(v);
                });
                let placed = self.cam_body_placed(&CamBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                });
                match placed {
                    Ok((_, placement)) => {
                        for c in placement
                            .linear
                            .iter()
                            .flatten()
                            .chain(&placement.translation)
                        {
                            f.f64(*c);
                        }
                    }
                    Err(e) => {
                        f.str(&e);
                    }
                }
            }
        }
        // A finish into undercuts follows the roughings of its side before
        // it on its spindle (mitcad#2549): what they leave decides whether
        // an undercut deeper than its insert cuts is refused. Their own
        // fingerprints (the roughing, its tool, its allowances and the
        // part), in order; suppressing, moving or editing one changes it.
        if let OperationKind::TurnFinish { side, plunge } = &op.kind
            && !plunge.is_none()
        {
            for earlier in setup.operations.iter().take_while(|o| o.id != op.id) {
                if !earlier.suppressed
                    && earlier.sub_spindle == op.sub_spindle
                    && matches!(&earlier.kind, OperationKind::TurnRough { side: s, .. } if s == side)
                {
                    f.u128(self.cam_fingerprint(setup, sf, machine, earlier));
                }
            }
        }
        // A 3-axis operation without bodies of its own machines the
        // setup's: their versions and placements.
        // So does an operation on a lathe: the turned part is the bodies'.
        let on_lathe = machine.is_some_and(|m| m.machine.lathe.is_some());
        // So does a Contour beside the line with a lead or a tangential
        // extension: they are checked against the setup's bodies
        // (mitcad#3079).
        // A 2D Chamfer's cone always is.
        let contour_checked = (matches!(op.kind, OperationKind::Contour { side } if side != Side::On)
            && (op.lead.is_some() || op.tangential_extension.is_some()))
            || matches!(op.kind, OperationKind::Chamfer2d { .. });
        if ((op.kind.machines_surfaces() || op.kind.is_turning() || on_lathe)
            && !op.inputs.iter().any(|i| matches!(i, CamInput::Body { .. })))
            || contour_checked
        {
            match self.cam_setup_bodies(setup) {
                Ok(bodies) => {
                    for (body, placement) in bodies {
                        f.option(self.body_version(body), |f, v| {
                            f.u128(v);
                        });
                        for c in placement
                            .linear
                            .iter()
                            .flatten()
                            .chain(&placement.translation)
                        {
                            f.f64(*c);
                        }
                    }
                }
                Err(e) => {
                    f.str(&e);
                }
            }
        }
        match sf {
            Ok(sf) => {
                let frame = sf.frame;
                for v in [
                    frame.origin,
                    frame.x,
                    frame.y,
                    frame.z,
                    sf.stock_min,
                    sf.stock_max,
                ] {
                    for c in v {
                        f.f64(c);
                    }
                }
                f.f64(sf.bodies_top).f64(sf.safe_z);
            }
            Err(e) => {
                f.str(e);
            }
        }
        for (value, kind) in setup_values.values().into_iter().chain(op.values()) {
            match value.evaluate(params, kind) {
                Ok(v) => f.f64(v),
                Err(e) => f.str(&e),
            };
        }
        for input in &op.inputs {
            let (body, sketch) = input.source();
            if let Some(body) = body {
                f.option(self.body_version(body), |f, v| {
                    f.u128(v);
                });
            }
            if let Some(sketch) = sketch {
                let version = self.result.sketches.get(&sketch).map(|s| s.version);
                f.option(version, |f, v| {
                    f.u128(v);
                });
            }
            // Where its occurrence places it: moving the occurrence moves
            // the outline (nothing for the design's own coordinates).
            match self.cam_input_placement(input) {
                Ok(placement) if placement.is_identity() => {}
                Ok(placement) => {
                    for c in placement
                        .linear
                        .iter()
                        .flatten()
                        .chain(&placement.translation)
                    {
                        f.f64(*c);
                    }
                }
                Err(e) => {
                    f.str(&e);
                }
            }
            // Where its copies lie on a nest's sheet (mitcad#3362): nesting
            // again moves the outlines.
            if let Ok(sf) = sf
                && sf.nest.is_some()
            {
                match self.cam_nest_moves(sf, input) {
                    Ok(moves) => {
                        f.u64(moves.len() as u64);
                        for m in moves {
                            for c in m.linear.iter().flatten().chain(&m.translation) {
                                f.f64(*c);
                            }
                        }
                    }
                    Err(e) => {
                        f.str(&e);
                    }
                }
            }
            if let CamInput::Point { at, occurrence } = input {
                // A blind wall can change depth without moving its axis.
                if op.auto_bottom_from_selection
                    && op.depths.bottom.is_none()
                    && matches!(op.kind, OperationKind::Drill { .. })
                    && let GeomRef::Face { body, .. } = at
                {
                    f.option(self.body_version(*body), |f, v| {
                        f.u128(v);
                    });
                }
                match self.cam_point(at, occurrence) {
                    Ok(p) => {
                        for c in p {
                            f.f64(c);
                        }
                    }
                    Err(e) => {
                        f.str(&e);
                    }
                }
            }
        }
        // Router Edge milling follows its Router Edge's last build and its
        // body's placement (mitcad#2604, step 7), on a nest's sheet its
        // copies' places there (mitcad#3698).
        if let OperationKind::RouterEdge {
            feature,
            occurrence,
        } = &op.kind
        {
            self.cam_router_fingerprint(*feature, occurrence, sf.as_ref().ok(), &mut f);
        }
        f.finish()
    }

    /// Computes a setup's operations (all, or those of `only`).
    fn compute_cam_setup(&self, index: usize, only: Option<&[u32]>) -> SetupRun<'_> {
        let setup = &self.state.cam.setups[index];
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state.cam.machine(m));
        let frame = self.cam_setup_frame(setup);
        // In order: a rest machining from earlier operations takes their
        // toolpaths as computed here (mitcad#2821).
        let mut operations: Vec<Computed> = Vec::new();
        // Toolpaths already computed ([`CamComputed`]).
        let kept = self.side_cache::<CamComputed>();
        for op in setup
            .operations
            .iter()
            .filter(|op| only.is_none_or(|ids| ids.contains(&op.id)))
        {
            // (Its fingerprint finds a Hole Selection's holes itself.)
            let fingerprint = self.cam_fingerprint(setup, &frame, machine, op);
            // A drilling's Hole Selection (H1b): the holes it finds now
            // are its inputs.
            let (op, refused) = match frame
                .as_ref()
                .map(|sf| self.cam_op_with_holes(setup, sf, op))
            {
                Ok(Ok(op)) => (op, None),
                Ok(Err(e)) => (std::borrow::Cow::Borrowed(op), Some(e)),
                Err(_) => (std::borrow::Cow::Borrowed(op), None),
            };
            let op = op.as_ref();
            let key = (setup.id, op.id, fingerprint);
            let result = (!op.suppressed).then(|| match (&frame, machine) {
                (Err(e), _) => Err(e.clone()),
                (Ok(_), _) if refused.is_some() => Err(refused.clone().unwrap_or_default()),
                (Ok(_), None) => Err(NO_MACHINE.to_owned()),
                (Ok(sf), Some(m)) => match kept.get(key) {
                    // The fingerprint leaves out the name and the notes
                    // (B4): the kept toolpath takes today's.
                    Some(mut milled) => {
                        milled.program.name.clone_from(&op.name);
                        milled.program.notes.clone_from(&op.notes);
                        Ok(milled)
                    }
                    None => {
                        let result = self.cam_compute_operation(setup, sf, m, op, &operations);
                        if let Ok(milled) = &result {
                            kept.keep(key, milled);
                        }
                        result
                    }
                },
            });
            operations.push(Computed {
                id: op.id,
                name: op.name.clone(),
                fingerprint,
                result,
            });
        }
        SetupRun {
            frame,
            machine,
            operations,
        }
    }

    /// The machine check's findings of a computed program. Only the
    /// travel and keep-out checks need the work zero's machine position.
    fn cam_findings(setup: &CamSetup, run: &SetupRun<'_>, program: &Program) -> Value {
        let Some(machine) = run.machine else {
            return json!([]);
        };
        let placement = setup
            .placement
            .map(|work_origin| engine::Placement { work_origin });
        json!(engine::machine::check_with_optional_placement(
            &machine.machine,
            program,
            placement.as_ref(),
        ))
    }

    /// The run-alone check's findings (LK0) after the machine check's: per
    /// operation whose rapids cut the uncut stock when it runs on its own,
    /// the first such rapid (`{kind: alone, message, operation (its index
    /// in the program), move, at}`).
    fn cam_alone_findings(
        &self,
        setup: &CamSetup,
        run: &SetupRun<'_>,
        program: &Program,
        findings: &mut Value,
    ) {
        let (Ok(sf), Some(list)) = (&run.frame, findings.as_array_mut()) else {
            return;
        };
        let Ok(cuts) = self.cam_rapid_cuts_alone(setup, sf, program) else {
            return;
        };
        let mut last = None;
        for cut in cuts {
            if last == Some(cut.operation) {
                continue;
            }
            last = Some(cut.operation);
            list.push(json!({
                "kind": "alone",
                "message": cut.message,
                "operation": cut.operation,
                "move": cut.move_index,
                "at": cut.at,
            }));
        }
    }

    /// The post settings of a setup, with its probing option.
    fn cam_post_settings(setup: &CamSetup) -> engine::PostSettings {
        let mut value = serde_json::to_value(&setup.post.settings).unwrap_or_else(|_| json!({}));
        if setup.probe_work_zero
            && let Value::Object(map) = &mut value
        {
            map.insert("probe_work_zero".to_owned(), json!(true));
        }
        serde_json::from_value(value).unwrap_or_else(|_| setup.post.settings.clone())
    }

    /// A setup's work frame as JSON (model coordinates), or its error.
    fn cam_frame_json(frame: &Result<SetupFrame, String>) -> Value {
        match frame {
            Ok(sf) => {
                let mut out = json!({
                    "origin": sf.frame.origin,
                    "x": sf.frame.x,
                    "y": sf.frame.y,
                    "z": sf.frame.z,
                    "stock_min": sf.stock_min,
                    "stock_max": sf.stock_max,
                    "bodies_top": sf.bodies_top,
                    "safe_z": sf.safe_z,
                });
                // The machined bodies' own box (the model box points).
                if let Some((lo, hi)) = sf.model_box {
                    out["model_min"] = json!(lo);
                    out["model_max"] = json!(hi);
                }
                out
            }
            Err(e) => json!({"error": e}),
        }
    }

    // Commands.

    /// What is wrong with a setup in this design: its machine, bodies,
    /// references and values.
    fn check_cam_setup(&self, cam: &CamState, setup: &CamSetup) -> Result<(), ModelError> {
        check_setup(setup).map_err(invalid)?;
        if let Some(machine) = &setup.machine
            && cam.machine(machine).is_none()
        {
            return Err(invalid(
                "The design keeps no such machine: put the machine in first.",
            ));
        }
        let mut bodies = setup.bodies.clone();
        bodies.extend(setup.stock.body());
        if bodies.iter().any(|b| self.body_shape(b.body).is_none()) {
            return Err(invalid(
                "A body of the setup is not in the design at the timeline marker.",
            ));
        }
        for body in &bodies {
            self.cam_body_placed(body).map_err(invalid)?;
        }
        // What holds the stock (FX2): apart from what is cut.
        let held = self.cam_fixture_paths(setup).map_err(invalid)?;
        for body in &bodies {
            let path = self
                .cam_path(self.body_component(body.body), &body.occurrence)
                .map_err(invalid)?;
            if held.iter().any(|(b, p)| *b == body.body && *p == path) {
                return Err(invalid(format!(
                    "{} is both a fixture and a body the setup machines: take it out of one.",
                    self.body_name(body.body)
                )));
            }
        }
        for (value, kind) in setup.values() {
            value.evaluate(self.parameters(), kind).map_err(invalid)?;
        }
        let on_lathe = setup
            .machine
            .as_ref()
            .and_then(|m| cam.machine(m))
            .is_some_and(|m| m.machine.lathe.is_some());
        // A mill's orientation, Y pick and flips (mitcad#3012): none on a
        // lathe, and neither a pick nor a flip of the axis that follows.
        if on_lathe && setup.wcs.mill_axes_set() {
            return Err(invalid(LATHE_AXES));
        }
        if on_lathe && !setup.fixtures.is_empty() {
            return Err(invalid(fixture_library::ON_LATHE));
        }
        // A nest's sheet (mitcad#3362): kept by the nest, cut on a mill.
        if let Some(sheet) = &setup.nest {
            if cam
                .nest(sheet.nest)
                .is_none_or(|n| n.sheet(&sheet.sheet).is_none())
            {
                return Err(invalid(
                    "The nest sheet the setup machines is gone: nest the parts again.",
                ));
            }
            if on_lathe {
                return Err(invalid(
                    "A nest's sheets are machined on a mill, not on a lathe.",
                ));
            }
        }
        setup.wcs.check_axes().map_err(invalid)?;
        if let Some(y) = &setup.wcs.y {
            self.cam_placement(self.cam_ref_owner(y), &setup.wcs.y_occurrence)
                .map_err(invalid)?;
            if self.resolve_axis(y).is_err() {
                return Err(invalid(
                    "The work Y cannot be found: pick a straight edge or an axis.",
                ));
            }
        }
        if let Some(z) = &setup.wcs.z {
            self.cam_placement(self.cam_ref_owner(z), &setup.wcs.z_occurrence)
                .map_err(invalid)?;
            if self.resolve_plane(z).is_err() && self.resolve_axis(z).is_err() {
                return Err(invalid(
                    "The work Z cannot be found: pick a planar face, a plane or an axis.",
                ));
            }
        }
        if let Some(x) = &setup.wcs.x {
            self.cam_placement(self.cam_ref_owner(x), &setup.wcs.x_occurrence)
                .map_err(invalid)?;
            if self.resolve_axis(x).is_err() {
                return Err(invalid(
                    "The work X cannot be found: pick a straight edge or an axis.",
                ));
            }
        }
        // A mill's work axes as its frame takes them: picks along each
        // other are refused here too (mitcad#3012). A lathe has its own.
        if !on_lathe {
            self.cam_work_axes(&setup.wcs).map_err(invalid)?;
        }
        // A lathe's own work zeros, and a flat face across the spindle
        // axis as the point (its Z), only on a lathe.
        if setup.wcs.origin.lathe_only() && !on_lathe {
            return Err(invalid(LATHE_ZERO_ON_MILL));
        }
        // Whether a face or plane is across the axis is told by the
        // setup's work: the axis needs the bodies.
        if let WcsOrigin::Point { at, occurrence } = &setup.wcs.origin
            && let Err(e) = self.cam_point(at, occurrence)
        {
            match self.cam_plane_origin(at, occurrence) {
                Some(Ok(_)) if !on_lathe => return Err(invalid(LATHE_FACE_ZERO_ON_MILL)),
                Some(Ok(_)) => {}
                Some(Err(placement)) => return Err(invalid(placement)),
                None => return Err(invalid(e)),
            }
        }
        // Its toolpath patterns (PT1): on a mill, not on a nest's sheet,
        // their operations together, their values good.
        if !setup.patterns.is_empty() {
            if on_lathe {
                return Err(invalid(
                    "Toolpath patterns are for mill setups: a lathe setup has none.",
                ));
            }
            if setup.nest.is_some() {
                return Err(invalid(
                    "A nest's sheet places its parts itself: it has no toolpath patterns.",
                ));
            }
            setup.check_patterns_together().map_err(invalid)?;
            for pattern in &setup.patterns {
                self.cam_engine_pattern(pattern, None)
                    .and_then(|p| p.validate().map_err(|e| e.message))
                    .map_err(|e| invalid(format!("{}: {e}", pattern.name)))?;
            }
        }
        // Each manual G-code block after an operation of the setup
        // (mitcad#2506).
        for block in setup.manual_blocks() {
            if let Some(after) = block.after
                && !setup.operations.iter().any(|o| o.id == after)
            {
                return Err(invalid(format!(
                    "The manual G-code {} follows an operation the setup does not have.",
                    block.name
                )));
            }
        }
        // Each points profile in use kept (mitcad#2766).
        for op in &setup.operations {
            crate::cam::check_profile_reference(setup, op).map_err(invalid)?;
        }
        Ok(())
    }

    /// What is wrong with an operation in its setup: its tool, inputs and
    /// values.
    fn check_cam_operation(
        &self,
        cam: &CamState,
        setup: &CamSetup,
        op: &CamOperation,
    ) -> Result<(), ModelError> {
        check_operation(op).map_err(invalid)?;
        // Hole Selection finds a mill setup's holes (H1b).
        if matches!(op.kind, OperationKind::Drill { holes: Some(_), .. })
            && self.cam_on_lathe(setup)
        {
            return Err(invalid(holes::LATHE_SELECTION));
        }
        // A points profile of its setup (mitcad#2766).
        crate::cam::check_profile_reference(setup, op).map_err(invalid)?;
        if let Some(machine) = setup.machine.as_deref().and_then(|m| cam.machine(m))
            && machine.tools.get(op.tool).is_none()
        {
            return Err(invalid(format!(
                "The setup's machine has no tool {}.",
                op.tool
            )));
        }
        // Turning on a lathe, milling on a mill (mitcad#1869); on a lathe
        // with a C axis and live tools, milling and drilling with them
        // (mitcad#2067).
        if let Some(machine) = setup.machine.as_deref().and_then(|m| cam.machine(m)) {
            let lathe = machine.machine.lathe.as_ref();
            let mills = lathe.is_some_and(|l| l.mills());
            if let Some(lathe) = lathe
                && !op.kind.is_turning()
            {
                if !lathe.mills() {
                    return Err(invalid(
                        "The setup's machine is a lathe: give it turning operations.",
                    ));
                }
                if !op.kind.cuts_live() {
                    return Err(invalid(
                        "On a lathe, live tools face, contour, pocket, clear adaptively and drill.",
                    ));
                }
            }
            if lathe.is_none() && op.kind.is_turning() {
                return Err(invalid(
                    "Turning operations need a lathe as the setup's machine.",
                ));
            }
            if !mills && op.live.is_some() {
                return Err(invalid(
                    "Live tools need a lathe with a C axis and live tools as the setup's machine.",
                ));
            }
            // The part's back on the sub-spindle (mitcad#2319), turned or
            // cut with live tools (mitcad#2375).
            if op.sub_spindle && !lathe.is_some_and(|l| l.axes.sub_spindle) {
                return Err(invalid(
                    "The lathe has no sub-spindle to turn the part's back.",
                ));
            }
            // A live tool for a live operation, held the way it cuts.
            if let (Some(_), Some(tool)) = (lathe, machine.tools.get(op.tool)) {
                let place = op.live.unwrap_or_default();
                if op.kind.is_turning() && !tool.shape.is_turning() {
                    return Err(invalid(format!(
                        "Tool {} is a live tool: turning needs a lathe tool.",
                        op.tool
                    )));
                }
                if !op.kind.is_turning() {
                    if tool.shape.is_turning() {
                        return Err(invalid(format!(
                            "Tool {} is a lathe tool: a live tool's operation needs a milling tool or a drill.",
                            op.tool
                        )));
                    }
                    let mount = tool.mount.unwrap_or_default();
                    // The B head and the Y axis (mitcad#2319).
                    if let Some(l) = lathe {
                        if mount == LiveMount::Head && !l.has_b() {
                            return Err(invalid(format!(
                                "Tool {} sits in a B head, which the lathe does not have.",
                                op.tool
                            )));
                        }
                        if place == LivePlace::Plane && !l.has_y() {
                            return Err(invalid(
                                "A live tool cuts on a plane with the Y axis, which the lathe does not have.",
                            ));
                        }
                    }
                    match (place, mount) {
                        (LivePlace::Face, LiveMount::Radial) => {
                            return Err(invalid(format!(
                                "Tool {} sits in a radial holder: it cuts the diameter, not the face.",
                                op.tool
                            )));
                        }
                        (LivePlace::Diameter, LiveMount::Axial) => {
                            return Err(invalid(format!(
                                "Tool {} sits in an axial holder: it cuts the face, not the diameter.",
                                op.tool
                            )));
                        }
                        _ => {}
                    }
                }
            }
        }
        for input in &op.inputs {
            let (body, sketch) = input.source();
            if body.is_some_and(|b| self.body_shape(b).is_none()) {
                return Err(invalid(
                    "A body the operation reads is not in the design at the timeline marker.",
                ));
            }
            if sketch.is_some_and(|s| self.sketch_output(s).is_none()) {
                return Err(invalid(
                    "A sketch the operation reads is not evaluated at the timeline marker.",
                ));
            }
            self.cam_input_placement(input).map_err(invalid)?;
            if let CamInput::Point { at, occurrence } = input {
                self.cam_point(at, occurrence).map_err(invalid)?;
            }
        }
        for (value, kind) in op.values() {
            value.evaluate(self.parameters(), kind).map_err(invalid)?;
        }
        // A Turn Threading's Insert Tip Radius (mitcad#3641): not below 0,
        // refused again at Generate should a parameter take it there.
        if let OperationKind::TurnThread {
            tip_radius: Some(tip),
            ..
        } = &op.kind
        {
            let mm = tip
                .evaluate(self.parameters(), ValueKind::Length)
                .map_err(invalid)?;
            if !(mm.is_finite() && mm >= 0.0) {
                return Err(invalid("The Insert Tip Radius must be zero or more."));
            }
        }
        // Stock Contours' Stock Offset: not below 0.
        if let Some(offset) = &op.stock_offset {
            let mm = offset
                .evaluate(self.parameters(), ValueKind::Length)
                .map_err(invalid)?;
            if !(mm.is_finite() && mm >= 0.0) {
                return Err(invalid("The Stock Offset must be zero or more."));
            }
        }
        // Adaptive clearing's maximum engagement (mitcad#2824) or its
        // Optimal Load, as its generation takes them.
        if let OperationKind::Adaptive {
            max_engagement,
            optimal_load,
            min_cutting_radius,
            no_engagement_feed,
            lift_height,
            min_ramp_diameter,
            max_ramp_stepdown,
            ramp_clearance,
            ..
        } = &op.kind
        {
            if let Some(step) = max_ramp_stepdown {
                let mm = step
                    .evaluate(self.parameters(), ValueKind::Length)
                    .map_err(invalid)?;
                if !(mm.is_finite() && mm > 0.0) {
                    return Err(invalid("The Maximum Ramp Stepdown must be more than 0."));
                }
            }
            if let Some(height) = ramp_clearance {
                let mm = height
                    .evaluate(self.parameters(), ValueKind::Length)
                    .map_err(invalid)?;
                if !(mm.is_finite() && mm >= 0.0) {
                    return Err(invalid("The Ramp Clearance Height must be zero or more."));
                }
            }
            if let Some(min) = min_ramp_diameter {
                let mm = min
                    .evaluate(self.parameters(), ValueKind::Length)
                    .map_err(invalid)?;
                if !(mm.is_finite() && mm > 0.0) {
                    return Err(invalid("The Minimum Ramp Diameter must be more than 0."));
                }
            }
            if let Some(lift) = lift_height {
                let mm = lift
                    .evaluate(self.parameters(), ValueKind::Length)
                    .map_err(invalid)?;
                if !(mm.is_finite() && mm >= 0.0) {
                    return Err(invalid("The Lift Height must be zero or more."));
                }
            }
            if let Some(feed) = no_engagement_feed {
                let mm = feed
                    .evaluate(self.parameters(), ValueKind::Length)
                    .map_err(invalid)?;
                if !(mm.is_finite() && mm > 0.0) {
                    return Err(invalid("The No-Engagement Feedrate must be more than 0."));
                }
            }
            if let Some(radius) = min_cutting_radius {
                let mm = radius
                    .evaluate(self.parameters(), ValueKind::Length)
                    .map_err(invalid)?;
                if !(mm.is_finite() && mm >= 0.0) {
                    return Err(invalid("The Minimum Cutting Radius must be zero or more."));
                }
            }
            if max_engagement.is_some() && optimal_load.is_some() {
                return Err(invalid(
                    "Set the Optimal Load or the Maximum Engagement, not both.",
                ));
            }
            if let Some(engagement) = max_engagement {
                let degrees = engagement
                    .evaluate(self.parameters(), ValueKind::Angle)
                    .map_err(invalid)?;
                if !(degrees.is_finite() && degrees > 0.0 && degrees < 180.0) {
                    return Err(invalid(MAX_ENGAGEMENT));
                }
            }
            if let Some(load) = optimal_load {
                let mm = load
                    .evaluate(self.parameters(), ValueKind::Length)
                    .map_err(invalid)?;
                let diameter = setup
                    .machine
                    .as_deref()
                    .and_then(|m| cam.machine(m))
                    .and_then(|m| m.tools.get(op.tool))
                    .map(|t| t.diameter);
                if !(mm.is_finite() && mm > 0.0 && diameter.is_none_or(|d| mm < d)) {
                    return Err(invalid(OPTIMAL_LOAD));
                }
            }
        }
        if let Some(Entry::Helix {
            diameter: Some(d), ..
        }) = &op.entry
        {
            let mm = d
                .evaluate(self.parameters(), ValueKind::Length)
                .map_err(invalid)?;
            if !(mm.is_finite() && mm > 0.0) {
                return Err(invalid("The Helical Ramp Diameter must be more than 0."));
            }
        }
        if let Some(Entry::Helix { .. } | Entry::Ramp { .. }) = &op.entry
            && matches!(
                op.kind,
                OperationKind::Drill { .. }
                    | OperationKind::Facing { .. }
                    | OperationKind::Chamfer2d { .. }
                    | OperationKind::RasterFinish { .. }
                    | OperationKind::WaterlineFinish { .. }
                    | OperationKind::RouterEdge { .. }
            )
        {
            return Err(invalid(
                "Ramp and helix entries are for contours and the clearing operations.",
            ));
        }
        // Router Edge milling takes its cut from its Router Edge
        // (mitcad#2604, step 7).
        if let OperationKind::RouterEdge { feature, .. } = &op.kind {
            if !matches!(
                self.feature(*feature).map(|e| &e.def),
                Some(crate::features::FeatureDef::RouterEdge(_))
            ) {
                return Err(invalid(
                    "Router Edge milling runs a Router Edge: choose one of the design's Router Edges.",
                ));
            }
            if !op.inputs.is_empty() {
                return Err(invalid(
                    "Router Edge milling takes its edges and paths from its Router Edge: it has no picks of its own.",
                ));
            }
            if op.depths.top.is_some() || op.depths.bottom.is_some() {
                return Err(invalid(
                    "Router Edge milling cuts from its Router Edge's face down to its depth: leave Top and Bottom empty.",
                ));
            }
            if op.stepover.is_some() || op.stock_to_leave.is_some() {
                return Err(invalid(
                    "Router Edge milling runs its bit along its Router Edge's cut: it has no stepover and leaves no stock.",
                ));
            }
        }
        if op.tabs.is_some() && !matches!(op.kind, OperationKind::Contour { .. }) {
            return Err(invalid("Holding tabs are for contours."));
        }
        if let OperationKind::Chamfer2d {
            width,
            tip_offset,
            clearance,
            ..
        } = &op.kind
        {
            let mm = |v: &Option<CamValue>| {
                v.as_ref()
                    .map(|v| v.evaluate(self.parameters(), ValueKind::Length))
                    .transpose()
                    .map_err(invalid)
            };
            if mm(width)?.is_some_and(|w| !(w.is_finite() && w > 0.0)) {
                return Err(invalid("The Chamfer Width must be more than 0."));
            }
            if mm(tip_offset)?.is_some_and(|t| !(t.is_finite() && t >= 0.0)) {
                return Err(invalid("The Chamfer Tip Offset must be 0 or more."));
            }
            if mm(clearance)?.is_some_and(|c| !(c.is_finite() && c >= 0.0)) {
                return Err(invalid("The Chamfer Clearance must be 0 or more."));
            }
            if self.cam_on_lathe(setup) {
                return Err(invalid("A 2D Chamfer is cut on a mill."));
            }
        }
        // A 2D Chamfer goes as deep as its width asks, at each edge's own
        // height.
        if matches!(op.kind, OperationKind::Chamfer2d { .. })
            && (op.depths.bottom.is_some()
                || op.depths.step_down.is_some()
                || op.stock_to_leave.is_some())
        {
            return Err(invalid(
                "A 2D Chamfer has no Bottom, Stepdown or Stock to Leave: its Chamfer Width and Chamfer Tip Offset set how deep it goes.",
            ));
        }
        let finishing = op.finishing_passes.is_some()
            || op.finish_feedrate.is_some()
            || op.repeat_finishing_pass
            || op.finishing_overlap.is_some();
        if finishing
            && !matches!(
                op.kind,
                OperationKind::Contour { .. } | OperationKind::Pocket
            )
        {
            return Err(invalid(
                "Finishing passes, the finish feedrate, the repeated finishing pass and the finishing overlap are for contours and pockets.",
            ));
        }
        if op
            .finishing_passes
            .as_ref()
            .is_some_and(|p| !(1..=100).contains(&p.count))
        {
            return Err(invalid("An operation has 1 to 100 finishing passes."));
        }
        let depths = op.finishing_stepdowns.is_some() || op.order_by_depth;
        if depths
            && !matches!(
                op.kind,
                OperationKind::Contour { .. } | OperationKind::Pocket
            )
        {
            return Err(invalid(
                "Finishing stepdowns and Order by Depth are for contours and pockets.",
            ));
        }
        if op.finish_only_at_final_depth && !matches!(op.kind, OperationKind::Contour { .. }) {
            return Err(invalid("Finish Only at Final Depth is for contours."));
        }
        if op.order_by_step && !matches!(op.kind, OperationKind::Pocket) {
            return Err(invalid("Order by Step is for pockets."));
        }
        if (op.stock_contours || op.extension_method.is_some() || op.stock_offset.is_some())
            && !matches!(
                op.kind,
                OperationKind::Pocket | OperationKind::Adaptive { .. }
            )
        {
            return Err(invalid(
                "Stock Contours is for pockets and Adaptive Clearing.",
            ));
        }
        if op.axial_stock_to_leave.is_some()
            && !matches!(
                op.kind,
                OperationKind::Contour { .. }
                    | OperationKind::Pocket
                    | OperationKind::Adaptive { .. }
                    | OperationKind::Rest { .. }
            )
        {
            return Err(invalid(
                "Axial (floor) Stock to Leave is for contours, pockets, adaptive clearing and rest machining.",
            ));
        }
        if op
            .finishing_stepdowns
            .as_ref()
            .is_some_and(|f| f.count > 100)
        {
            return Err(invalid("An operation has 0 to 100 finishing stepdowns."));
        }
        Ok(())
    }

    /// Adds a setup (`cam_setup_add`): the fields given, the rest by
    /// default (the design's only machine, when it keeps one). Returns its
    /// id.
    pub fn add_cam_setup(&mut self, input: CamSetupInput) -> Result<u32, ModelError> {
        let mut cam = self.state.cam.clone();
        if cam.setups.len() >= MAX_SETUPS {
            return Err(invalid(format!(
                "A design has at most {MAX_SETUPS} setups."
            )));
        }
        let id = cam.take_id();
        let mut setup = Self::new_cam_setup(&cam, id);
        input.apply(&mut setup);
        crate::cam::check_dialect(setup.dialect.as_deref()).map_err(invalid)?;
        self.check_cam_setup(&cam, &setup)?;
        cam.setups.push(setup);
        self.commit_cam(cam, "Add CAM Setup", id)
    }

    /// A new setup's defaults (`cam_setup_add` before its fields): the
    /// design's only machine, if it has one.
    fn new_cam_setup(cam: &CamState, id: u32) -> CamSetup {
        CamSetup {
            patterns: Vec::new(),
            id,
            name: format!("Setup {}", cam.setups.len() + 1),
            bodies: Vec::new(),
            fixtures: Vec::new(),
            stock: Stock::default(),
            stock_material: None,
            wcs: Default::default(),
            work_offset: 1,
            safe_height: CamValue::Number(15.0),
            machine: (cam.machines.len() == 1).then(|| cam.machines[0].id.clone()),
            dialect: None,
            post: Default::default(),
            probe_work_zero: false,
            placement: None,
            visible: true,
            operations: Vec::new(),
            lathe: None,
            nest: None,
            manual_code: Vec::new(),
        }
    }

    /// The `cam_setup_work` query: the work (zero, axes and stock, as
    /// `cam_setups` gives a setup's `work`) a setup would have with the
    /// fields given, the design unchanged: a new setup's (`setup` left
    /// out) or an edited one's. The setup panel draws its work zero from
    /// it while it is open. Fields the setup would be refused for give
    /// `{"error", "refused": true}`; fields it would be kept with but
    /// cannot be machined with (a bar shorter than the part, no spindle
    /// axis, mitcad#2837) give the setup's own work `{"error"}`, as
    /// `cam_setups` would after OK.
    pub fn cam_setup_work_json(
        &self,
        setup: Option<&SetupRef>,
        input: CamSetupInput,
    ) -> Result<Value, ModelError> {
        let cam = &self.state.cam;
        let mut edited = match setup {
            Some(setup) => cam.setups[self.cam_setup_index(setup)?].clone(),
            None => Self::new_cam_setup(cam, 0),
        };
        // A dialect is checked when it is set, as the commands check it.
        let dialect = match &input.dialect {
            Some(dialect) => crate::cam::check_dialect(dialect.as_deref()).map_err(invalid),
            None => Ok(()),
        };
        input.apply(&mut edited);
        let work = match dialect.and_then(|()| self.check_cam_setup(cam, &edited)) {
            Err(e) => json!({"error": e.to_string(), "refused": true}),
            Ok(()) if self.cam_on_lathe(&edited) => {
                Self::turn_frame_json(&self.turn_frame(&edited))
            }
            Ok(()) => Self::cam_frame_json(&self.cam_setup_frame(&edited)),
        };
        Ok(json!({"work": work}))
    }

    /// Sets the fields given of a setup (`cam_setup_edit`). Changes of
    /// `visible` alone are its eye ([`Self::set_cam_setup_visible`]).
    pub fn edit_cam_setup(
        &mut self,
        setup: &SetupRef,
        input: CamSetupInput,
    ) -> Result<(), ModelError> {
        if let Some(visible) = input.only_visibility() {
            return self.set_cam_setup_visible(setup, visible);
        }
        let index = self.cam_setup_index(setup)?;
        let mut cam = self.state.cam.clone();
        let mut edited = cam.setups[index].clone();
        // A dialect is checked when it is set: one the design was read with
        // stays through other edits (mitcad#2531).
        if let Some(dialect) = &input.dialect {
            crate::cam::check_dialect(dialect.as_deref()).map_err(invalid)?;
        }
        input.apply(&mut edited);
        // A points profile in use stays (mitcad#2817): its operations named.
        crate::cam::check_profiles_kept(&cam.setups[index], &edited).map_err(invalid)?;
        self.check_cam_setup(&cam, &edited)?;
        cam.setups[index] = edited;
        self.commit_cam(cam, "Edit CAM Setup", ())
    }

    /// Shows or hides a setup's toolpaths (its eye in the Browser, kept in
    /// the design): one undo step, `Show Setup 1` or `Hide Setup 1`, as a
    /// body's eye is; none when nothing changes. Not checked otherwise: a
    /// setup whose references are gone still shows and hides, and no
    /// toolpath goes out of date.
    pub fn set_cam_setup_visible(
        &mut self,
        setup: &SetupRef,
        visible: bool,
    ) -> Result<(), ModelError> {
        let index = self.cam_setup_index(setup)?;
        let mut cam = self.state.cam.clone();
        let label = format!(
            "{} {}",
            if visible { "Show" } else { "Hide" },
            cam.setups[index].name
        );
        cam.setups[index].visible = visible;
        self.commit_cam(cam, &label, ())
    }

    /// Deletes a setup with its operations (`cam_setup_delete`).
    pub fn delete_cam_setup(&mut self, setup: &SetupRef) -> Result<(), ModelError> {
        let index = self.cam_setup_index(setup)?;
        let mut cam = self.state.cam.clone();
        let removed = cam.setups.remove(index);
        // With the program last posted for it (mitcad#2838).
        cam.posted.retain(|p| p.setup != removed.id);
        self.commit_cam(cam, "Delete CAM Setup", ())
    }

    /// Moves a setup to a place in the order (`cam_setup_move`; past the
    /// end: last).
    pub fn move_cam_setup(&mut self, setup: &SetupRef, index: usize) -> Result<(), ModelError> {
        let from = self.cam_setup_index(setup)?;
        let mut cam = self.state.cam.clone();
        let moved = cam.setups.remove(from);
        let to = index.min(cam.setups.len());
        cam.setups.insert(to, moved);
        self.commit_cam(cam, "Move CAM Setup", ())
    }

    /// Adds an operation to a setup (`cam_operation_add`; `index` its
    /// place, last when left out). Returns its id.
    pub fn add_cam_operation(
        &mut self,
        setup: &SetupRef,
        input: CamOperationInput,
        index: Option<usize>,
    ) -> Result<u32, ModelError> {
        let s = self.cam_setup_index(setup)?;
        let mut cam = self.state.cam.clone();
        if cam.setups[s].operations.len() >= MAX_OPERATIONS {
            return Err(invalid(format!(
                "A setup has at most {MAX_OPERATIONS} operations."
            )));
        }
        let kind = input.kind.clone().ok_or_else(|| invalid(NO_KIND))?;
        let tool = match (input.tool, &kind) {
            (Some(tool), _) => tool,
            // Router Edge milling takes its Router Edge's bit from the
            // machine's tool library (mitcad#2604, step 7).
            (None, OperationKind::RouterEdge { feature, .. }) => {
                let machine = cam.setups[s]
                    .machine
                    .as_deref()
                    .and_then(|m| cam.machine(m));
                self.cam_router_tool(*feature, machine).map_err(invalid)?
            }
            (None, _) => return Err(invalid("An operation needs its tool's number.")),
        };
        let id = cam.take_id();
        let count = cam.setups[s]
            .operations
            .iter()
            .filter(|o| o.kind.id() == kind.id())
            .count()
            + 1;
        let name = format!("{} {count}", kind.words());
        let mut op = self.new_cam_operation(&cam.setups[s], id, name, kind, tool);
        input.apply(&mut op);
        self.check_cam_operation(&cam, &cam.setups[s], &op)?;
        self.cam_check_flips(&cam.setups[s], &op)?;
        let operations = &mut cam.setups[s].operations;
        let at = index.unwrap_or(operations.len()).min(operations.len());
        operations.insert(at, op);
        self.commit_cam(cam, "Add CAM Operation", id)
    }

    /// A new operation of `kind` cutting with `tool` in `setup`, its values
    /// empty: a contour or drilling on a mill resolves an empty Bottom from
    /// its picks (mitcad#2702; `cam_operation_add` before its fields are set,
    /// and the new operations `cam_auto_bottom` and `cam_operation_auto` ask of).
    fn new_cam_operation(
        &self,
        setup: &CamSetup,
        id: u32,
        name: String,
        mut kind: OperationKind,
        tool: u32,
    ) -> CamOperation {
        // A new Turn Threading takes up the partial-profile correction
        // without a standard (mitcad#3641).
        kind.settle_tip_correction(None);
        let auto_bottom_from_selection = matches!(
            kind,
            OperationKind::Contour { .. } | OperationKind::Drill { .. }
        ) && !self.cam_on_lathe(setup);
        CamOperation {
            id,
            name,
            kind,
            tool,
            inputs: Vec::new(),
            depths: Default::default(),
            auto_bottom_from_selection,
            heights: Default::default(),
            cutting: Default::default(),
            stepover: None,
            stock_to_leave: None,
            axial_stock_to_leave: None,
            direction: Default::default(),
            spindle: Default::default(),
            coolant: Default::default(),
            entry: None,
            tabs: None,
            lead: None,
            lead_out: None,
            entry_positions: Vec::new(),
            tangential_extension: None,
            notes: String::new(),
            background: None,
            finishing_passes: None,
            finish_feedrate: None,
            repeat_finishing_pass: false,
            finishing_overlap: None,
            contour_ramp: None,
            finishing_stepdowns: None,
            finish_only_at_final_depth: false,
            order_by_depth: false,
            order_by_step: false,
            stock_contours: false,
            extension_method: None,
            stock_offset: None,
            flipped_outlines: Vec::new(),
            suppressed: false,
            visible: true,
            generated: None,
            turning: None,
            live: None,
            plane: None,
            sub_spindle: false,
        }
    }

    /// The setup and index of an operation.
    fn cam_operation_index(&self, operation: u32) -> Result<(usize, usize), ModelError> {
        self.state
            .cam
            .find_operation(operation)
            .ok_or_else(|| invalid("There is no such CAM operation."))
    }

    /// Sets the fields given of an operation (`cam_operation_edit`).
    pub fn edit_cam_operation(
        &mut self,
        operation: u32,
        input: CamOperationInput,
    ) -> Result<(), ModelError> {
        if let Some(visible) = input.only_visibility() {
            return self.set_cam_operation_visible(operation, visible);
        }
        let (s, o) = self.cam_operation_index(operation)?;
        let mut cam = self.state.cam.clone();
        let mut edited = cam.setups[s].operations[o].clone();
        // A Contour's flipped outlines follow their outlines through a
        // change of the picks (mitcad#3018, `contour_sides`).
        let flips_given = input.flipped_outlines.is_some();
        input.apply(&mut edited);
        self.cam_edited_flips(
            &cam.setups[s],
            &cam.setups[s].operations[o],
            &mut edited,
            flips_given,
        )?;
        self.check_cam_operation(&cam, &cam.setups[s], &edited)?;
        self.cam_check_flips(&cam.setups[s], &edited)?;
        cam.setups[s].operations[o] = edited;
        self.commit_cam(cam, "Edit CAM Operation", ())
    }

    /// Shows or hides an operation's toolpath (its eye in the Browser, S4b,
    /// kept in the design): one undo step, `Show Adaptive 1` or `Hide
    /// Adaptive 1`, as a setup's eye is. Not checked otherwise, and no
    /// toolpath goes out of date.
    pub fn set_cam_operation_visible(
        &mut self,
        operation: u32,
        visible: bool,
    ) -> Result<(), ModelError> {
        let (s, o) = self.cam_operation_index(operation)?;
        let mut cam = self.state.cam.clone();
        let op = &mut cam.setups[s].operations[o];
        let label = format!("{} {}", if visible { "Show" } else { "Hide" }, op.name);
        op.visible = visible;
        self.commit_cam(cam, &label, ())
    }

    /// Deletes an operation (`cam_operation_delete`).
    pub fn delete_cam_operation(&mut self, operation: u32) -> Result<(), ModelError> {
        let (s, o) = self.cam_operation_index(operation)?;
        let mut cam = self.state.cam.clone();
        // The manual G-code after it stays where it was (mitcad#2506).
        cam.setups[s].operation_leaves(o);
        cam.setups[s].operations.remove(o);
        self.commit_cam(cam, "Delete CAM Operation", ())
    }

    /// Moves an operation to a place in its setup's order, or into another
    /// setup (`cam_operation_move`; past the end: last).
    pub fn move_cam_operation(
        &mut self,
        operation: u32,
        setup: Option<&SetupRef>,
        index: usize,
    ) -> Result<(), ModelError> {
        let (s, o) = self.cam_operation_index(operation)?;
        let target = match setup {
            Some(setup) => self.cam_setup_index(setup)?,
            None => s,
        };
        let mut cam = self.state.cam.clone();
        // Into another setup, the manual G-code after it stays where it
        // was; within its setup it moves with it (mitcad#2506).
        if target != s {
            cam.setups[s].operation_leaves(o);
        }
        let moved = cam.setups[s].operations.remove(o);
        if target != s {
            if cam.setups[target].operations.len() >= MAX_OPERATIONS {
                return Err(invalid(format!(
                    "A setup has at most {MAX_OPERATIONS} operations."
                )));
            }
            self.check_cam_operation(&cam, &cam.setups[target], &moved)?;
            self.cam_check_flips(&cam.setups[target], &moved)?;
        }
        let operations = &mut cam.setups[target].operations;
        let to = index.min(operations.len());
        operations.insert(to, moved);
        // A pattern's operations stay together (PT1).
        cam.setups[target].check_patterns_together().map_err(|e| {
            invalid(format!(
                "{e} Move it within them, or take it out of the pattern."
            ))
        })?;
        self.commit_cam(cam, "Move CAM Operation", ())
    }

    /// A copy of an operation right after it in its setup
    /// (`cam_operation_duplicate`, mitcad#3019): its saved values and
    /// references, a new id, the name with the next free number (" (2)",
    /// " (3)" when that is taken; a copy of a copy numbers from the same
    /// name), not generated yet. Returns the copy's id.
    pub fn duplicate_cam_operation(&mut self, operation: u32) -> Result<u32, ModelError> {
        self.duplicate_cam_operation_to(operation, None, None)
    }

    /// [`Self::duplicate_cam_operation`], the copy put into `setup` (its
    /// own when none) at `index` (past the end: last; none: right after
    /// it): Copy and Paste of operations (idea C2). Into another setup it
    /// is checked as a move into it is (its tool on that setup's machine,
    /// the flips) and is in no pattern; a copy right after its operation in
    /// a pattern is in the pattern too.
    pub fn duplicate_cam_operation_to(
        &mut self,
        operation: u32,
        setup: Option<&SetupRef>,
        index: Option<usize>,
    ) -> Result<u32, ModelError> {
        let (s, o) = self.cam_operation_index(operation)?;
        let target = match setup {
            Some(setup) => self.cam_setup_index(setup)?,
            None => s,
        };
        let mut cam = self.state.cam.clone();
        if cam.setups[target].operations.len() >= MAX_OPERATIONS {
            return Err(invalid(format!(
                "A setup has at most {MAX_OPERATIONS} operations."
            )));
        }
        let mut copy = cam.setups[s].operations[o].clone();
        let name = duplicate_name(&cam, &copy.name);
        copy.id = cam.take_id();
        copy.name = name;
        copy.generated = None;
        let id = copy.id;
        let right_after = target == s && index.is_none_or(|i| i == o + 1);
        if target != s {
            self.check_cam_operation(&cam, &cam.setups[target], &copy)?;
            self.cam_check_flips(&cam.setups[target], &copy)?;
        }
        // A copy of a pattern's operation right after it is in the pattern
        // too (PT1).
        if right_after && let Some(p) = cam.setups[s].pattern_of(operation) {
            cam.setups[s].patterns[p].operations.push(id);
        }
        let operations = &mut cam.setups[target].operations;
        let to = index.unwrap_or(o + 1).min(operations.len());
        operations.insert(to, copy);
        cam.setups[target].check_patterns_together().map_err(|e| {
            invalid(format!(
                "{e} Paste it before or after the pattern's operations."
            ))
        })?;
        self.commit_cam(cam, "Duplicate CAM Operation", id)
    }

    /// Puts a machine with its tool library into the design
    /// (`cam_machine_put`), replacing the one of its id.
    pub fn put_cam_machine(&mut self, machine: CamMachine) -> Result<(), ModelError> {
        machine.check().map_err(invalid)?;
        let mut cam = self.state.cam.clone();
        // The holders of the user's own its tools name: the design keeps a
        // copy (TL6b), as for one tool.
        for tool in &machine.tools.tools {
            if let Some(holder) = tool.holder.as_deref() {
                part_holders::bring_cam_holder(&mut cam, holder);
            }
        }
        match cam.machines.iter_mut().find(|m| m.id == machine.id) {
            Some(m) => *m = machine,
            None => {
                if cam.machines.len() >= crate::cam::MAX_MACHINES {
                    return Err(invalid(format!(
                        "A design keeps at most {} machines.",
                        crate::cam::MAX_MACHINES
                    )));
                }
                cam.machines.push(machine);
            }
        }
        self.commit_cam(cam, "Set CAM Machine", ())
    }

    /// Takes a machine out of the design (`cam_machine_delete`); refused
    /// while a setup uses it.
    pub fn delete_cam_machine(&mut self, id: &str) -> Result<(), ModelError> {
        let mut cam = self.state.cam.clone();
        let index = cam
            .machines
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(|| invalid("The design keeps no such machine."))?;
        if cam.setups.iter().any(|s| s.machine.as_deref() == Some(id)) {
            return Err(invalid(
                "A setup uses the machine: choose another machine for it first.",
            ));
        }
        cam.machines.remove(index);
        self.commit_cam(cam, "Delete CAM Machine", ())
    }

    fn cam_machine_index(&self, id: &str) -> Result<usize, ModelError> {
        self.state
            .cam
            .machines
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(|| invalid("The design keeps no such machine."))
    }

    /// Puts a tool into a machine's tool library (`cam_tool_put`),
    /// replacing the one of its number. Lengths may be given with units.
    /// Returns the tool as kept.
    pub fn put_cam_tool(
        &mut self,
        machine: &str,
        tool: &CamToolInput,
    ) -> Result<crate::cam::CamTool, ModelError> {
        let index = self.cam_machine_index(machine)?;
        let keep_rows = tool.cutting_data.is_none();
        let tool = tool.resolve(self.parameters()).map_err(invalid)?;
        let mut cam = self.state.cam.clone();
        // Lathe tools on a lathe, milling tools on a mill, and live tools on
        // a lathe with a C axis and live tools (mitcad#1869, mitcad#2067).
        crate::cam::tool_fits(&tool, &cam.machines[index].machine).map_err(invalid)?;
        let tools = &mut cam.machines[index].tools;
        if tools.get(tool.number).is_none() && tools.tools.len() >= crate::cam::MAX_TOOLS {
            return Err(invalid(format!(
                "A tool library has at most {} tools.",
                crate::cam::MAX_TOOLS
            )));
        }
        // An edit knows nothing of where the tool came from: the tool it
        // replaces keeps telling.
        let mut tool = tool;
        if let Some(previous) = tools.get(tool.number) {
            tool.source = previous.source.clone();
            tool.own = previous.own.clone();
            if keep_rows {
                tool.cutting_data = previous.cutting_data.clone();
            }
        }
        tools.put(tool.clone());
        // A holder of the user's own it names: the design keeps a copy
        // (TL6b).
        if let Some(holder) = tool.holder.as_deref() {
            part_holders::bring_cam_holder(&mut cam, holder);
        }
        self.commit_cam(cam, "Set CAM Tool", tool)
    }

    /// Takes a tool out of a machine's library (`cam_tool_delete`).
    pub fn delete_cam_tool(&mut self, machine: &str, number: u32) -> Result<(), ModelError> {
        let index = self.cam_machine_index(machine)?;
        let mut cam = self.state.cam.clone();
        if !cam.machines[index].tools.remove(number) {
            return Err(invalid(format!("The machine has no tool {number}.")));
        }
        self.commit_cam(cam, "Delete CAM Tool", ())
    }

    /// Generates the toolpaths of a setup, or of every setup
    /// (`cam_generate`): each operation that computes records the
    /// fingerprint of its inputs (one undo step, `Generate Toolpaths`,
    /// none when every one was up to date). Returns per operation its
    /// state (`up_to_date`, `failed`, `suppressed`), cut length (mm), time
    /// (minutes) and `error`; per setup the machine check's `findings` and
    /// the setup's own `error` (its work frame, or no machine). Milling
    /// setups also report `spatial_checks_skipped`. The checks run on the
    /// operations that computed; when one failed the setup says
    /// `checks_partial` (mitcad#5405). An operation that
    /// fails for its own reason is kept as failed for the queries until
    /// its inputs change ([`CamFailures`], mitcad#2841).
    pub fn generate_cam(&mut self, setup: Option<&SetupRef>) -> Result<Value, ModelError> {
        self.generate_cam_operations(setup, None)
    }

    /// [`Self::generate_cam`], of some operations of one milling setup when
    /// `operations` is given (idea C3: Generate on an operation): each with
    /// every earlier operation of the setup, which it may follow (kept
    /// toolpaths cost nothing); the later ones are not computed and go out
    /// of date where they follow it. The checks then see that part of the
    /// program only (`checks_partial`): Simulate and Post check it whole.
    pub fn generate_cam_operations(
        &mut self,
        setup: Option<&SetupRef>,
        operations: Option<&[u32]>,
    ) -> Result<Value, ModelError> {
        let indices: Vec<usize> = match (setup, operations) {
            (Some(setup), _) => vec![self.cam_setup_index(setup)?],
            // Some operations without their setup: the setup they are in.
            (None, Some(ids)) => {
                let found = ids.first().and_then(|id| {
                    self.state
                        .cam
                        .setups
                        .iter()
                        .position(|st| st.operations.iter().any(|o| o.id == *id))
                });
                match found {
                    Some(index) => vec![index],
                    None if ids.is_empty() => {
                        return Err(invalid("Name the operations to generate."));
                    }
                    None => {
                        return Err(invalid(format!("There is no operation {}.", ids[0])));
                    }
                }
            }
            (None, None) => (0..self.state.cam.setups.len()).collect(),
        };
        // The operations up to the last one asked, in the setup's order.
        let only: Option<Vec<u32>> = match operations {
            None => None,
            Some(ids) => {
                let [index] = indices[..] else {
                    return Err(invalid("Name the operations to generate."));
                };
                let st = &self.state.cam.setups[index];
                if self.cam_on_lathe(st) {
                    return Err(invalid(
                        "A lathe setup is generated whole: generate the setup.",
                    ));
                }
                if ids.is_empty() {
                    return Err(invalid("Name the operations to generate."));
                }
                if let Some(id) = ids
                    .iter()
                    .find(|id| !st.operations.iter().any(|o| o.id == **id))
                {
                    return Err(invalid(format!(
                        "The setup {} has no operation {id}.",
                        st.name
                    )));
                }
                let last = st
                    .operations
                    .iter()
                    .rposition(|o| ids.contains(&o.id))
                    .unwrap_or(0);
                Some(st.operations[..=last].iter().map(|o| o.id).collect())
            }
        };
        let mut cam = self.state.cam.clone();
        let mut setups = Vec::new();
        let failures = self.side_cache::<CamFailures>();
        for index in indices {
            if self.cam_on_lathe(&self.state.cam.setups[index]) {
                setups.push(self.generate_turning(index, &mut cam)?);
                continue;
            }
            let run = self.compute_cam_setup(index, only.as_deref());
            let rapid = run.machine.map_or(5000.0, |m| m.machine.rapid_feed);
            // The setup's own failure (its work frame, no machine) fails
            // every operation: it is reported as the setup's (mitcad#2841).
            let setup_failed = run.frame.is_err() || run.machine.is_none();
            let mut operations = Vec::new();
            for computed in &run.operations {
                let mut entry = json!({"id": computed.id, "name": computed.name});
                let failure = match &computed.result {
                    Some(Err(e)) if !setup_failed => Some((computed.fingerprint, e.clone())),
                    _ => None,
                };
                failures.record(computed.id, failure);
                match &computed.result {
                    None => entry["state"] = json!("suppressed"),
                    Some(Ok(milled)) => {
                        let op = &milled.program;
                        if let Some(bottom) = milled.bottom {
                            bottom.write_json(&mut entry);
                        }
                        if let Some(target) = cam.setups[index]
                            .operations
                            .iter_mut()
                            .find(|o| o.id == computed.id)
                        {
                            target.generated = Some(hex(computed.fingerprint));
                        }
                        entry["state"] = json!("up_to_date");
                        if !milled.notes.is_empty() {
                            entry["notes"] = json!(milled.notes);
                        }
                        entry["cut_length"] = json!(op.toolpath.cut_length());
                        entry["duration"] = json!(op.toolpath.duration(rapid));
                        entry["moves"] = json!(op.toolpath.moves.len());
                    }
                    Some(Err(e)) => {
                        entry["state"] = json!("failed");
                        entry["error"] = json!(e);
                    }
                }
                operations.push(entry);
            }
            let setup_ref = &self.state.cam.setups[index];
            // The checks run on the operations that computed: a failed one
            // is left out and said by `checks_partial` (mitcad#5405).
            let (checked, partial) = self.cam_checks_program(setup_ref, &run);
            let findings = match checked {
                Some((program, places)) => {
                    let mut findings = Self::cam_findings(setup_ref, &run, &program);
                    self.cam_alone_findings(setup_ref, &run, &program, &mut findings);
                    self.cam_fixture_findings(setup_ref, &run, &program, &mut findings);
                    Self::cam_findings_of_copies(&mut findings, &places, &run);
                    findings
                }
                None => json!([]),
            };
            let mut value = json!({
                "id": setup_ref.id,
                "name": setup_ref.name,
                "operations": operations,
                "findings": findings,
                "spatial_checks_skipped": run.machine.is_some() && setup_ref.placement.is_none(),
            });
            if only.is_some() || partial {
                value["checks_partial"] = json!(true);
            }
            // No machine is the setup's error once an operation needs one.
            let needs_machine = run.operations.iter().any(|c| c.result.is_some());
            match (&run.frame, run.machine) {
                (Err(e), _) => value["error"] = json!(e),
                (Ok(_), None) if needs_machine => value["error"] = json!(NO_MACHINE),
                _ => {}
            }
            setups.push(value);
        }
        self.commit_cam(cam, "Generate Toolpaths", json!({"setups": setups}))
    }

    // Queries.

    /// An operation as JSON with its state: `failed` with its `error` while
    /// the last Generate's failure still holds for its inputs
    /// (mitcad#2841, [`CamFailures`]), unless it is up to date or
    /// suppressed.
    fn cam_operation_json(&self, op: &CamOperation, fingerprint: u128) -> Value {
        let mut value = serde_json::to_value(op).unwrap_or_else(|_| json!({}));
        let state = state(op, fingerprint);
        let failure = match state {
            "up_to_date" | "suppressed" => None,
            _ => self.side_cache::<CamFailures>().error(op.id, fingerprint),
        };
        match failure {
            Some(error) => {
                value["state"] = json!("failed");
                value["error"] = json!(error);
            }
            None => value["state"] = json!(state),
        }
        value
    }

    /// A setup as JSON: its definition, its work frame (`work`, model
    /// coordinates, or its `error`) and its operations with their states.
    fn cam_setup_json(&self, index: usize) -> Value {
        let setup = &self.state.cam.setups[index];
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state.cam.machine(m));
        let frame = self.cam_setup_frame(setup);
        let mut operations: Vec<Value> = setup
            .operations
            .iter()
            .map(|op| self.cam_operation_json(op, self.cam_fingerprint(setup, &frame, machine, op)))
            .collect();
        // Each operation's tool by name, for the browser's tool row under
        // it (2026-12-12): none when the machine has no such tool.
        if let Some(machine) = machine {
            for (op, value) in setup.operations.iter().zip(operations.iter_mut()) {
                if let Some(tool) = machine.tools.tools.iter().find(|t| t.number == op.tool) {
                    value["tool_name"] = json!(tool.name);
                }
            }
        }
        let lathe = self.cam_on_lathe(setup);
        if lathe {
            // An operation on the main spindle after the sub-spindle's: its
            // problem in words for the operation list and the panels, as
            // Generate refuses it (mitcad#2392).
            let misplaced = turning::main_after_sub(setup);
            for (op, value) in setup.operations.iter().zip(operations.iter_mut()) {
                if misplaced.contains(&op.id) {
                    value["problem"] = json!(turning::MAIN_AFTER_SUB);
                }
            }
        }
        let mut value = serde_json::to_value(setup).unwrap_or_else(|_| json!({}));
        // Always reported (the file writes it only when off).
        value["visible"] = json!(setup.visible);
        value["operations"] = json!(operations);
        if lathe {
            // A lathe setup's work: on the spindle axis (mitcad#1869).
            value["work"] = Self::turn_frame_json(&self.turn_frame(setup));
            value["turning"] = json!(true);
        } else {
            value["work"] = Self::cam_frame_json(&frame);
            // Each toolpath pattern's copies as they are cut (PT1): numbers
            // and shifts (work X, Y), the spacings worked out; or its error.
            if let (Ok(sf), Some(list)) = (
                &frame,
                value.get_mut("patterns").and_then(Value::as_array_mut),
            ) {
                for (pattern, row) in setup.patterns.iter().zip(list.iter_mut()) {
                    row["copies"] = match self
                        .cam_engine_pattern(pattern, Some(sf))
                        .and_then(|p| p.copies().map_err(|e| e.message).map(|c| (p, c)))
                    {
                        Ok((engine_pattern, copies)) => {
                            row["count"] = json!(engine_pattern.count());
                            row["spacings"] = match engine_pattern.kind {
                                engine::pattern::PatternKind::Linear { spacing, .. } => {
                                    json!([spacing])
                                }
                                engine::pattern::PatternKind::Grid {
                                    spacing, spacing2, ..
                                } => {
                                    json!([spacing, spacing2])
                                }
                            };
                            // Copies closer than the stock's size: their
                            // stock overlaps (a warning, not refused).
                            let steps = match engine_pattern.kind {
                                engine::pattern::PatternKind::Linear {
                                    direction,
                                    count,
                                    spacing,
                                } => vec![(direction, count, spacing)],
                                engine::pattern::PatternKind::Grid {
                                    direction,
                                    count,
                                    spacing,
                                    direction2,
                                    count2,
                                    spacing2,
                                } => vec![
                                    (direction, count, spacing),
                                    (direction2, count2, spacing2),
                                ],
                            };
                            let overlaps = steps.iter().any(|&(direction, count, spacing)| {
                                let size = crate::cam::pattern::auto_spacing(
                                    direction,
                                    sf.stock_min,
                                    sf.stock_max,
                                ) - crate::cam::pattern::AUTO_GAP;
                                count > 1 && spacing < size - 1e-6
                            });
                            if overlaps {
                                row["warning"] = json!(
                                    "The copies are closer than the stock is wide: their stock overlaps. \
                                     Make the spacing at least the stock's size."
                                );
                            }
                            json!(copies)
                        }
                        Err(e) => {
                            row["error"] = json!(e);
                            json!([])
                        }
                    };
                }
            }
        }
        // The setup's own error (mitcad#2891), as Generate gives it: what
        // keeps the whole setup from being computed, its work's error, or
        // no machine while it has an operation to compute. The Browser
        // marks the setup's row with it.
        let needs_machine = setup.operations.iter().any(|op| !op.suppressed);
        let error = value["work"]["error"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| (machine.is_none() && needs_machine).then(|| NO_MACHINE.to_owned()));
        if let Some(error) = error {
            value["error"] = json!(error);
        }
        let dialect = setup
            .dialect
            .clone()
            .or_else(|| machine.map(|m| m.machine.controller.clone()));
        value["effective_dialect"] = json!(dialect);
        // The program last posted to a file (mitcad#2838), in brief.
        if let Some(posted) = self.state.cam.posted.iter().find(|p| p.setup == setup.id) {
            value["last_post"] = json!({"date": posted.date, "dialect": posted.dialect,
                                         "units": posted.units, "lines": posted.lines});
        }
        value
    }

    /// The `cam_setups` query: every setup (see [`Self::cam_setup_json`])
    /// and the design's machines (`{id, name, controller, tools}`).
    pub fn cam_setups_json(&self) -> Value {
        let setups: Vec<Value> = (0..self.state.cam.setups.len())
            .map(|i| self.cam_setup_json(i))
            .collect();
        let machines: Vec<Value> = self
            .state
            .cam
            .machines
            .iter()
            .map(|m| {
                json!({"id": m.id, "name": m.machine.name, "controller": m.machine.controller,
                       "tools": m.tools.tools.len()})
            })
            .collect();
        json!({"setups": setups, "machines": machines})
    }

    /// The `cam_operations` query: a setup's operations with their states.
    pub fn cam_operations_json(&self, setup: &SetupRef) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let value = self.cam_setup_json(index);
        Ok(json!({"setup": value["id"], "operations": value["operations"]}))
    }

    /// The `cam_toolpaths` query: a setup's toolpaths computed now (all
    /// operations, or `operations`), in work coordinates with the work
    /// frame to place them; per operation its `toolpath` (`moves`),
    /// `tool`, `cut_length`, `duration`, `bounds` or `error`; the machine
    /// check's `findings` of the operations that computed, with
    /// `checks_partial` when an operation failed (mitcad#5405). Milling
    /// setups also report `spatial_checks_skipped`.
    pub fn cam_toolpaths_json(
        &self,
        setup: &SetupRef,
        operations: Option<&[u32]>,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        if self.cam_on_lathe(&self.state.cam.setups[index]) {
            return self.turning_toolpaths_json(index, operations);
        }
        let setup = &self.state.cam.setups[index];
        let run = self.compute_cam_setup(index, operations);
        let rapid = run.machine.map_or(5000.0, |m| m.machine.rapid_feed);
        let ops: Vec<Value> = run
            .operations
            .iter()
            .map(|computed| {
                let op = setup.operation(computed.id);
                let mut value = json!({
                    "id": computed.id,
                    "name": computed.name,
                    "state": op.map_or("not_generated", |op| state(op, computed.fingerprint)),
                });
                match &computed.result {
                    None => {}
                    Some(Ok(milled)) => {
                        let op = &milled.program;
                        if let Some(bottom) = milled.bottom {
                            bottom.write_json(&mut value);
                        }
                        value["toolpath"] = json!(op.toolpath);
                        // The stick-out with it: Simulate draws the
                        // spindle's nose that far up (mitcad#3629).
                        value["tool"] = json!({"number": op.tool.number, "name": op.tool.name,
                                               "diameter": op.tool.diameter,
                                               "length": op.tool.length});
                        value["spindle_rpm"] = json!(op.spindle_rpm);
                        value["work_offset"] = json!(setup.work_offset);
                        value["cut_length"] = json!(op.toolpath.cut_length());
                        value["duration"] = json!(op.toolpath.duration(rapid));
                        value["bounds"] = json!(op.toolpath.bounds());
                    }
                    Some(Err(e)) => value["error"] = json!(e),
                }
                value
            })
            .collect();
        // On the operations that computed, as Generate's (mitcad#5405).
        let (checked, partial) = self.cam_checks_program(setup, &run);
        let findings = match checked {
            Some((program, places)) => {
                let mut findings = Self::cam_findings(setup, &run, &program);
                Self::cam_findings_of_copies(&mut findings, &places, &run);
                findings
            }
            None => json!([]),
        };
        let mut value = json!({
            "setup": setup.id,
            "work": Self::cam_frame_json(&run.frame),
            "operations": ops,
            "findings": findings,
            "spatial_checks_skipped": run.machine.is_some() && setup.placement.is_none(),
        });
        if partial {
            value["checks_partial"] = json!(true);
        }
        // The holder and the spindle body above the tool as the machine
        // has them, one cylinder up from the gauge line (Simulate's Holder
        // and spindle, mitcad#3629).
        if let Some(m) = run.machine {
            let spindle = &m.machine.spindle;
            if spindle.nose_diameter > 0.0 && spindle.nose_length > 0.0 {
                value["spindle_nose"] = json!({"diameter": spindle.nose_diameter,
                                               "length": spindle.nose_length});
            }
        }
        Ok(value)
    }

    /// The `cam_post` query: a setup's program as the G-code of its
    /// dialect (or `dialect`), in its units (or `units`); `{text,
    /// extension, dialect, label, units, compare, record}`, `compare` the
    /// repeat post against the program last posted and `record` what
    /// `cam_post_record` keeps when it is written (mitcad#2838). A post of
    /// the user's own (`my:<id>`) writes as the design keeps it. Refused
    /// while an operation fails.
    ///
    /// With `operations` (mitcad#2806), only those of the setup, in its
    /// order: each computed as in the whole setup (after the setup's
    /// earlier operations), so with the moves it has in the whole
    /// program; the program named for them ([`PostSelection`]), with
    /// `selection` in the result and no `compare` or `record` (the
    /// setup's program last posted is the whole one). Every operation
    /// named is the whole program.
    ///
    /// With `gate.check` a milling program is checked first as Simulate
    /// checks it (the post gate, H8, `post_gate`): with problems,
    /// `{blocked, message, checks}` and no text, unless
    /// `gate.write_anyway`; then the text lists them at its start and the
    /// answer has `checks`. Without either, written as before.
    pub fn cam_post_json(
        &self,
        setup: &SetupRef,
        dialect: Option<&str>,
        units: Option<engine::Units>,
        operations: Option<&[u32]>,
        copies: Option<&[u32]>,
        gate: &crate::cam::simulate::PostGate,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let selection = PostSelection::of(&self.state.cam.setups[index], operations)?;
        if self.cam_on_lathe(&self.state.cam.setups[index]) {
            if copies.is_some() {
                return Err(invalid(
                    "A lathe setup has no toolpath patterns to post copies of.",
                ));
            }
            return self.turning_post_json(index, dialect, units, selection.as_ref());
        }
        // Only some copies of the patterns (idea B3): the others skipped
        // for this post alone.
        let placed = match copies {
            Some(copies) => Some(
                self.state.cam.setups[index]
                    .with_only_copies(copies)
                    .map_err(invalid)?,
            ),
            None => None,
        };
        let setup = placed.as_ref().unwrap_or(&self.state.cam.setups[index]);
        let only = selection.as_ref().map(|s| s.ids.as_slice());
        let run = self.compute_cam_setup(index, only);
        let machine = run.machine.ok_or_else(|| invalid(NO_MACHINE))?;
        let id = dialect
            .map(str::to_owned)
            .or_else(|| setup.dialect.clone())
            .unwrap_or_else(|| machine.machine.controller.clone());
        // A post of the user's own the design keeps, refused in words
        // before anything is written when it is missing or does not fit.
        let mine = self.cam_my_post(&id, false)?;
        let builtin = match &mine {
            Some(_) => None,
            None => Some(
                engine::dialect(&id)
                    .ok_or_else(|| invalid("MitCad does not write G-code for that controller."))?,
            ),
        };
        let mut program = self.cam_program(setup, &run).map_err(invalid)?;
        if let Some(selection) = &selection {
            program.name = selection.name.clone();
        }
        if let Some(copies) = copies {
            let mut numbers: Vec<u32> = copies.to_vec();
            numbers.sort_unstable();
            numbers.dedup();
            let list = numbers
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            program.name = if numbers.len() == 1 {
                format!("{} - copy {list} only", program.name)
            } else {
                format!("{} - copies {list} only", program.name)
            };
        }
        // The post gate (H8), when asked (Post Process asks): held while
        // Simulate finds problems, unless written anyway with them listed
        // at its start.
        let checks = if gate.check || gate.write_anyway {
            self.cam_post_checks(&SetupRef::Id(setup.id), only, gate)?
        } else {
            Vec::new()
        };
        if !checks.is_empty() && !gate.write_anyway {
            return Ok(post_gate::blocked_json(checks));
        }
        program.failed_checks = post_gate::failed_checks(&checks);
        let mut settings = Self::cam_post_settings(setup);
        if let Some(units) = units {
            settings.units = units;
        }
        let (text, extension, label) = match (&mine, &builtin) {
            (Some((post, _)), _) => {
                let template = post
                    .milling
                    .as_ref()
                    .ok_or_else(|| invalid("This post of your own is no milling post."))?;
                // A pattern's work offset per copy (PT1) is the built-in
                // posts' only.
                if program.operations.iter().any(|o| o.copy.is_some()) {
                    return Err(invalid(
                        "A post of your own writes a toolpath pattern with shifted coordinates only: \
                         turn off the work offset per copy.",
                    ));
                }
                let text = engine::my_post::post_milling(
                    &program,
                    template,
                    &settings,
                    Some(&machine.machine),
                )
                .map_err(|e| invalid(e.message))?;
                (text, post.extension().to_owned(), post.name.clone())
            }
            (None, Some(post)) => {
                let text = engine::post(&program, post.as_ref(), &settings, Some(&machine.machine))
                    .map_err(|e| invalid(e.message))?;
                (text, post.extension().to_owned(), post.label().to_owned())
            }
            (None, None) => {
                return Err(invalid("MitCad does not write G-code for that controller."));
            }
        };
        let fields = PostRecordFields {
            dialect: id.clone(),
            units: settings.units,
            program: my_post::fingerprint("mitcad-cam-posted-program", &program),
            choices: my_post::fingerprint(
                "mitcad-cam-posting-choices",
                &(
                    &id,
                    &settings,
                    &machine.machine,
                    mine.as_ref().map(|(_, d)| &d.post),
                ),
            ),
        };
        let (compare, record) = self.cam_post_compare(setup.id, &text, fields);
        let mut value = json!({
            "text": text,
            "extension": extension,
            "dialect": id,
            "label": label,
            "units": settings.units,
            "compare": compare,
            "record": record,
        });
        // Warnings that write anyway (HR1: a drill larger than its holes,
        // not accepted).
        let warnings: Vec<String> = setup
            .operations
            .iter()
            .filter(|o| only.is_none_or(|ids| ids.contains(&o.id)))
            .filter_map(|o| self.cam_drill_oversize(setup, o))
            .collect();
        if !warnings.is_empty() {
            value["warnings"] = json!(warnings);
        }
        if let Some((post, _)) = &mine {
            value["my_post"] = json!({"name": post.name, "version": post.version,
                                      "base": post.base});
        }
        if let Some(selection) = &selection {
            selection.mark(&mut value);
        }
        // Written anyway (H8): the problems it was written with.
        if !checks.is_empty() {
            value["checks"] = json!(checks);
        }
        Ok(value)
    }

    /// The `cam_machines` query: the design's machines with their tool
    /// libraries and the setups that use each.
    pub fn cam_machines_json(&self) -> Value {
        let machines: Vec<Value> = self
            .state
            .cam
            .machines
            .iter()
            .map(|m| {
                let mut value = serde_json::to_value(m).unwrap_or_else(|_| json!({}));
                let used: Vec<u32> = self
                    .state
                    .cam
                    .setups
                    .iter()
                    .filter(|s| s.machine.as_deref() == Some(m.id.as_str()))
                    .map(|s| s.id)
                    .collect();
                value["used_by"] = json!(used);
                value
            })
            .collect();
        json!({"machines": machines})
    }

    // The machine library.

    /// The `cam_library` query: the machines of the user's and the
    /// project's library (`project` the project's folder), and what could
    /// not be read.
    pub fn cam_library_json(&self, project: Option<&Path>) -> Value {
        let mut machines = Vec::new();
        let mut problems = Vec::new();
        let mut folders = Map::new();
        for kind in CamLibrary::ALL {
            let Ok(folder) = library::library_folder(kind, project) else {
                continue;
            };
            folders.insert(kind.id().to_owned(), json!(folder.display().to_string()));
            let (found, trouble) = library::read_library(kind, &folder);
            problems.extend(trouble);
            for m in found {
                let in_design = self
                    .state
                    .cam
                    .machines
                    .iter()
                    .find(|d| {
                        d.origin
                            .as_ref()
                            .is_some_and(|o| o.library == kind.id() && o.id == m.id)
                    })
                    .map(|d| d.id.clone());
                machines.push(json!({
                    "library": kind.id(),
                    "id": m.id,
                    "name": m.machine.name,
                    "controller": m.machine.controller,
                    "version": m.version,
                    "tools": m.tools.tools.len(),
                    "path": m.path.display().to_string(),
                    "in_design": in_design,
                }));
            }
        }
        // MitCad's example machines (mitcad#2901), after the libraries'.
        for (version, m) in library::example_machines() {
            let in_design = self
                .state
                .cam
                .machines
                .iter()
                .find(|d| {
                    d.origin
                        .as_ref()
                        .is_some_and(|o| o.library == library::EXAMPLES && o.id == m.id)
                })
                .map(|d| d.id.clone());
            machines.push(json!({
                "library": library::EXAMPLES,
                "id": m.id,
                "name": m.machine.name,
                "controller": m.machine.controller,
                "version": version,
                "tools": m.tools.tools.len(),
                "path": Value::Null,
                "in_design": in_design,
            }));
        }
        // The posts of the user's own (mitcad#2838).
        let (posts, trouble) = self.cam_library_posts(project);
        problems.extend(trouble);
        json!({"machines": machines, "posts": posts, "folders": folders, "problems": problems})
    }

    /// Copies one of MitCad's example machines with its tools into the
    /// design (`cam_machine_from_library` with `library` `examples`,
    /// mitcad#2901), as `id` there unless `as_id` is given; replaces the
    /// design's machine of that id. The copy is the design's to edit, its
    /// origin the example. Returns the id.
    pub fn copy_cam_example_machine(
        &mut self,
        id: &str,
        as_id: Option<&str>,
    ) -> Result<String, ModelError> {
        let (version, mut copy) = library::example_machines()
            .into_iter()
            .find(|(_, m)| m.id == id)
            .ok_or_else(|| invalid("MitCad has no example machine of that id."))?;
        copy.origin = Some(MachineOrigin {
            library: library::EXAMPLES.to_owned(),
            id: id.to_owned(),
            version,
        });
        if let Some(as_id) = as_id {
            copy.id = as_id.to_owned();
        }
        let kept = copy.id.clone();
        self.put_cam_machine(copy)?;
        Ok(kept)
    }

    /// The `cam_library_machine` query of an example machine
    /// (mitcad#2901): `{library, id, version, path (none), machine}`.
    pub fn cam_example_machine_json(&self, id: &str) -> Result<Value, ModelError> {
        let (version, m) = library::example_machines()
            .into_iter()
            .find(|(_, m)| m.id == id)
            .ok_or_else(|| invalid("MitCad has no example machine of that id."))?;
        Ok(json!({
            "library": library::EXAMPLES,
            "id": m.id,
            "version": version,
            "path": Value::Null,
            "machine": {"id": m.id, "machine": m.machine, "tools": m.tools},
        }))
    }

    /// Copies a library's machine with its tools into the design
    /// (`cam_machine_from_library`), as `id` there unless `as_id` is
    /// given; replaces the design's machine of that id. Returns the id.
    pub fn copy_cam_machine_from_library(
        &mut self,
        library_kind: CamLibrary,
        id: &str,
        project: Option<&Path>,
        as_id: Option<&str>,
    ) -> Result<String, ModelError> {
        let folder = library::library_folder(library_kind, project).map_err(invalid)?;
        let (found, _) = library::read_library(library_kind, &folder);
        let item = found
            .into_iter()
            .find(|m| m.id == id)
            .ok_or_else(|| invalid("The library has no such machine."))?;
        let mut copy = item.copy();
        if let Some(as_id) = as_id {
            copy.id = as_id.to_owned();
        }
        let kept = copy.id.clone();
        let controller = copy.machine.controller.clone();
        self.put_cam_machine(copy)?;
        // The post of the user's own it writes with, from the same library
        // when the design does not keep it yet (mitcad#2838).
        self.bring_cam_my_post(&controller, library_kind, project)?;
        // The holders of the user's own its tools name (TL6b).
        let mut cam = self.state.cam.clone();
        if let Some(machine) = cam.machine(&kept).cloned() {
            for tool in &machine.tools.tools {
                if let Some(holder) = tool.holder.as_deref() {
                    part_holders::bring_cam_holder(&mut cam, holder);
                }
            }
        }
        if cam.holders != self.state.cam.holders {
            self.commit_cam(cam, "Set CAM Holders", ())?;
        }
        Ok(kept)
    }

    /// Saves the design's machine with its tools into the user's or the
    /// project's library (`cam_machine_to_library`) as `as_id` (its own id
    /// when left out), the next version of that file; the design's copy
    /// then names it as its origin (an undo step, `Save CAM Machine`; the
    /// file stays). Returns the file and the version.
    pub fn save_cam_machine_to_library(
        &mut self,
        machine: &str,
        library_kind: CamLibrary,
        project: Option<&Path>,
        as_id: Option<&str>,
    ) -> Result<(PathBuf, u32), ModelError> {
        let index = self.cam_machine_index(machine)?;
        let folder = library::library_folder(library_kind, project).map_err(invalid)?;
        let id = as_id.unwrap_or(machine).to_owned();
        let saved = self.state.cam.machines[index].clone();
        let (path, version) = library::write_machine(&folder, &id, &saved).map_err(invalid)?;
        let mut cam = self.state.cam.clone();
        cam.machines[index].origin = Some(MachineOrigin {
            library: library_kind.id().to_owned(),
            id,
            version,
        });
        self.commit_cam(cam, "Save CAM Machine", (path, version))
    }
}

/// A drill's point length (H2a, Drill Tip Through Bottom): from its point
/// angle, `D / 2 / tan(angle / 2)`; a tool without a point angle (or a
/// flat one) has none.
pub(super) fn drill_point_length(tool: &crate::cam::CamTool) -> f64 {
    let angle = match tool.shape {
        ToolKind::Drill { point_angle } | ToolKind::SpotDrill { point_angle } => point_angle,
        _ => return 0.0,
    };
    if !(angle > 0.0 && angle < 180.0) {
        return 0.0;
    }
    tool.diameter / 2.0 / (angle.to_radians() / 2.0).tan()
}

/// A value that must not be below zero (none: zero), refused in words.
fn non_negative(value: Option<f64>, what: &str) -> Result<f64, String> {
    match value {
        None => Ok(0.0),
        Some(v) if v.is_finite() && v >= 0.0 => Ok(v),
        Some(_) => Err(format!("{what} must be zero or more.")),
    }
}
