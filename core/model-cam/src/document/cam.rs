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
//! as the parameters evaluate them (`crate::cam::values` lists them) and
//! the versions of the bodies and sketches it reads (its picks', and the
//! setup's bodies where [`bodies_read`] says so). `cam_generate` records it
//! in the operation; a fingerprint that differs later marks the toolpath
//! out of date.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::{Map, Value, json};

use super::{Document, ModelError, invalid};
use crate::cam::engine::pattern::CopyPlace;
use crate::cam::engine::{self, CamError, Program, ProgramOp, Toolpath};
use crate::cam::library::{self, CamLibrary};
use crate::cam::outline::{self, Chain, Seg, WorkFrame};
use crate::cam::{
    AdaptiveSettings, CamBody, CamInput, CamMachine, CamOperation, CamOperationInput, CamSetup,
    CamSetupInput, CamState, CamTool, CamToolInput, CamValue, Entry, LATHE_AXES, MAX_OPERATIONS,
    MAX_SETUPS, MachineOrigin, OperationKind, SetupRef, Stock, StockMaterial, StockPoint,
    ValueKind, WcsOrigin, check_operation, check_setup,
};
use crate::cam::{DrillCycleType, ToolKind, TurnDrillCycle};
// Rest machining from earlier operations' cut (mitcad#2821), and the other
// operations an operation goes by (mitcad#7223).
use crate::cam::RestSource;
use crate::cam::earlier::{self, rest_previous, rest_upstream};
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, ComponentUid};
use crate::kernel::Kernel;
use crate::topo::TopoName;
use crate::transform::Transform;
use mitcad_cam::geom::{Contour, Region};
use mitcad_cam::ops::RestStockOp;
use mitcad_cam::ops::{ContourOp, DrillOp, EarlierCut, FaceOp, PocketOp, RestOp, Side};
use mitcad_cam::stock::{self as sim, HeightMap, MAX_NODES, MIN_STEP, NODES_ACROSS_TOOL};
use mitcad_model::print_library::{Libraries, LibraryKind};
// The 3-axis operations (phase 3).
use crate::exchange::MeshTolerance;
use mitcad_cam::SpindleDirection;
use mitcad_cam::TriMesh;
use mitcad_cam::ops::{RasterOp, Roughing3dOp, RoundOp, Surface, WaterlineOp};
use mitcad_vec3::{cross, sub};

pub(crate) mod depths;
use depths::{BottomSource, ResolvedBottom};
// Which operations' toolpaths are made from the setup's bodies
// (mitcad#6617).
pub(crate) mod bodies_read;
// The values of an operation's empty fields for its panel (mitcad#2813).
pub(crate) mod auto_values;

// The stock simulation's query (mitcad#1013, phase 3).
pub(crate) mod simulate;
// Turning setups on a lathe (mitcad#1869).
pub(crate) mod turning;
// Live tools on a lathe with a C axis (mitcad#2067).
pub(crate) mod live;
// Machines and Tools…' libraries edited in place and tool tables
// (mitcad#2839).
pub(crate) mod tools;
// Standard tool libraries, tool cribs and the design's copies.
pub(crate) mod tool_libraries;
use crate::cam::{LiveMount, LivePlace};
// Posts of the user's own and the program last posted (mitcad#2838).
pub(crate) mod my_post;
use my_post::PostRecordFields;
// A Contour's outlines each cut on its own side (mitcad#3018).
pub(crate) mod contour_sides;
// Post Process of some of a setup's operations (mitcad#2806).
pub(crate) mod post_selection;
use post_selection::PostSelection;
// Select Chain: the loop of edges round the level face beside an edge
// (mitcad#3013).
pub(crate) mod chain;
pub(crate) mod edge_path;
// A mill setup's orientation, Y pick and flips (mitcad#3012).
pub(crate) mod work_axes;
// The part's bodies cut at a Contour's depths, for its leads and
// tangential extension (mitcad#3079).
pub(crate) mod contour_part;
// A Pocket's Stock Contours: its areas read against the setup's part,
// open where the part drops away (GitHub #1109).
pub(crate) mod stock_contours;
// Router Edge milling: a Router Edge's cut run with its own router bit
// (mitcad#2604, step 7).
pub(crate) mod router;
// Parts nested on stock sheets, a setup per sheet (mitcad#3362).
pub(crate) mod nest;
// The speeds and feeds calculator's query (`cam_cutting_calculate`).
pub(crate) mod cutting_calc;
use cutting_calc::AutoCutting;
pub(crate) mod playback;
pub(crate) mod setup_sheet;
pub(crate) mod sheet_tools;
pub(crate) mod timeline;
// What the player draws for each operation's tool (simulation S4a).
pub(crate) mod table;
pub(crate) mod tool_bodies;
// Holders of the user's own made from a part (TL6b).
pub(crate) mod part_holders;
// Toolpath patterns in the setup's program (PT1).
pub(crate) mod patterns;
// Sort by Tool (PT3).
pub(crate) mod sort;
// Split output by tool: one program per tool (mitcad#8006).
pub(crate) mod tool_split;
// Hole selection: the holes of a setup's bodies (H1a).
pub(crate) mod fixture_library;
pub(crate) mod fixtures;
pub(crate) mod templates;
// B1: drilling hops along the retract height where the way is clear.
pub(crate) mod cleared_top;
pub(crate) mod drill_hops;
pub(crate) mod drilled_first;
pub(crate) mod heights;
pub(crate) mod holes;
// Helical Bore's holes and their bottoms (mitcad#6014).
pub(crate) mod bore;
// Post Process holds a program Simulate finds problems in (H8).
pub(crate) mod post_gate;
// A 3-axis operation's Boundary faces of any shape: the area they cover
// seen down the tool axis (mitcad#5415).
pub(crate) mod covered_faces;
// The Boundary of a 3-axis operation: edges, and the tool inside it, on it
// or outside it.
pub(crate) mod boundary;
// V-Carve's clearance tools (VC4, mitcad#5834).
pub(crate) mod v_carve;
// A V-Carve's whole sketches, typed texts and letters, and Edit as Sketch
// (mitcad#5836).
pub(crate) mod typed_text;
// Deburr: what it reads, and what it left in words.
pub(crate) mod deburr;
// Trace: its lines and how deep it cuts them.
pub(crate) mod trace;
// Texture: its areas or curves, its values and what it keeps clear of.
pub(crate) mod texture;
// Thread Milling: its thread, places, depth and passes.
pub(crate) mod thread_mill;
// The design's threads as CAM reads them, and where an operation's differs
// (mitcad#7221).
pub(crate) mod model_threads;
// Horizontal Finishing: its picked floors and boundary (mitcad#6015).
pub(crate) mod horizontal;
// A Contour's holding tabs placed at picked points (mitcad#6197).
pub(crate) mod placed_tabs;
// The center of a Round Finishing's passes (mitcad#6017).
pub(crate) mod round;
// A rack changer's own moves checked in Simulate and before Post Process
// (mitcad#6620).
pub(crate) mod tool_changes;
// The way back to the work zero of a post that ends there (mitcad#8002).
pub(crate) mod work_zero_end;
// Copy and Paste of operations and setups.
pub(crate) mod paste;
// Rows on shallow ground, levels round walls.
pub(crate) mod slope;
// The stock that stands in its way, said and no more.
pub(crate) mod not_roughed;
// The setup sheet's unit, its parts and what heads its pages (mitcad#7224).
pub(crate) mod sheet_head;
pub(crate) mod sheet_parts;
pub(crate) mod sheet_units;
// Library items copied, renamed and deleted where they live (mitcad#7226).
pub(crate) mod library_items;
// The tools a design command's cutter can be taken from (mitcad#7226).
pub(crate) mod cutters;
// What a setup says of its Stock Material, and how its stock is cut
// (mitcad#7215).
pub(crate) mod stock_material;
// A fixed-size stock by the sketch outlines picked, without bodies
// (mitcad#8005).
pub(crate) mod sketch_stock;
// A mill's round bar stock (GitHub #2061).
pub(crate) mod round_stock;
// The Sanity Check: a setup's report before posting, and the saved file
// against the program it reviewed (mitcad#8011).
pub(crate) mod sanity_check;
pub(crate) mod sanity_compare;
pub(crate) mod sanity_pictures;

/// A Top Offset that puts the bodies over the stock.
pub(crate) const TOP_OFFSET_BELOW: &str =
    "The stock's Top Offset must be 0 or more: the bodies stand under its top.";

/// A setup's work coordinates and stock at the timeline marker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SetupFrame {
    frame: WorkFrame,
    /// The stock's box in work coordinates.
    stock_min: [f64; 3],
    stock_max: [f64; 3],
    /// The work axis the stock lies along when it is a round bar, which that
    /// box is round (GitHub #2061).
    bar: Option<crate::cam::BarAxis>,
    /// The highest work Z of the bodies it machines; without bodies the
    /// stock's top, of a fixed-size stock the picked outlines' (mitcad#8005).
    bodies_top: f64,
    /// The machined bodies' own box in work coordinates (the model box
    /// points); none without bodies.
    model_box: Option<([f64; 3], [f64; 3])>,
    /// Where tool changes and travel happen (work Z): the Clamp Height
    /// when that is higher.
    safe_z: f64,
    /// The Clamp Height (work Z) on a mill, when set:
    /// every move across that is not a cut at or above it.
    clamp_z: Option<f64>,
    /// The nest's sheet it machines (mitcad#3362): the indices of the
    /// nest and of its sheet.
    nest: Option<(usize, usize)>,
}

impl SetupFrame {
    /// The lowest a cut may end (work Z) and still leave a floor over the
    /// stock's bottom, by more than the check's `tolerance`.
    fn over_the_bottom(&self, tolerance: f64) -> f64 {
        self.stock_min[2] + 2.0 * tolerance
    }
}

/// The outlines and points an operation's inputs give, in work
/// coordinates.
#[derive(Debug, Default)]
pub(crate) struct Outlines {
    /// Closed outlines nested into regions, each with its height.
    regions: Vec<(Region, f64)>,
    /// For each of `regions`, what it was picked as.
    region_sources: Vec<AreaSource>,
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
    /// The texts of a Trace.
    traced_texts: Vec<trace::TracedText>,
    /// The regions that are letters of a text, by their index in
    /// `regions` (mitcad#5836): a V-Carve names a letter too narrow.
    letters: std::collections::BTreeMap<usize, engine::ops::VCarveLetter>,
}

/// What a closed outline's region was picked as: a face's holes
/// may be cut over; inside the model's own edges or a sketch's outline the
/// part's bosses are found and gone round, the edges' refused where the
/// part stands inside them otherwise, the sketch's (often a feature not
/// modelled) then cleared as they are; the stock's and the others' are
/// cleared as they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum AreaSource {
    Face,
    Edges,
    Sketch,
    #[default]
    Other,
}

impl Outlines {
    /// As [`Self::add_loops`], the regions a letter of a text when
    /// `letter` says so (mitcad#5836).
    fn add_letter_loops(
        &mut self,
        loops: Vec<Contour>,
        z: f64,
        letter: Option<engine::ops::VCarveLetter>,
    ) {
        let first = self.regions.len();
        self.add_loops(loops, z, AreaSource::Sketch);
        if let Some(letter) = letter {
            for k in first..self.regions.len() {
                self.letters.insert(k, letter.clone());
            }
        }
    }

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

    /// Says once why something picked is left out.
    fn leave_out(&mut self, why: &str) {
        if !self.left_out.iter().any(|said| said == why) {
            self.left_out.push(why.to_owned());
        }
    }

    /// Closed outlines at a height: regions with islands.
    fn add_loops(&mut self, loops: Vec<Contour>, z: f64, source: AreaSource) {
        for region in outline::regions(&loops) {
            self.contours.push((region.outer.clone(), z));
            self.regions.push((region, z));
            self.region_sources.push(source);
        }
        for contour in loops {
            self.widen(&contour);
            self.all.push((contour, z));
        }
    }

    fn add_chain(&mut self, chain: Chain, source: AreaSource) {
        if chain.contour.closed {
            self.add_loops(vec![chain.contour], chain.z, source);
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
/// How many pitches over the hole a rigid tapping starts by itself, for its
/// feed to get in step with the spindle in the air (as on a lathe).
const PITCHES_ABOVE: f64 = 3.0;
/// What LinuxCNC's rigid tapping does past its programmed end, noted on a
/// tapping that ends inside the stock (mitcad#6477).
const RIGID_TAP_RUNS_ON: &str = "G33.1 runs on past the tap's Bottom until the spindle has stopped and turned back, often by a few threads: leave that much room under it in the hole. How far is the machine's own: measure it with a tapping in the air.";
/// A V-Carve's open chains of picked sketch curves (mitcad#5917): left
/// out, the closed areas carved; with nothing else picked, its error.
const V_CARVE_OPEN_LEFT_OUT: &str = "An open chain of the picked sketch curves is left out, as a V-Carve carves closed areas only: close it with Join Open Ends in its sketch.";
/// An Inlay's (mitcad#8015): of both halves alike.
const INLAY_OPEN_LEFT_OUT: &str = "An open chain of the picked sketch curves is left out, as an Inlay takes closed areas only: close it with Join Open Ends in its sketch.";
/// Picked sketch curves whose outline crosses itself (mitcad#5835).
const CROSSES_ITSELF: &str = "An outline of the picked sketch curves crosses itself, so it is left out with the outlines nested with it: repair it in its sketch with Merge Regions or find the place with Check Sketch.";
/// Picked sketch curves whose outlines cross each other (mitcad#5835).
const CROSS_EACH_OTHER: &str = "Outlines of the picked sketch curves cross each other, so they are left out with the outlines nested with them: weld them into one with Merge Regions in their sketch.";

/// A V-Carve's overlapping outlines whose nesting is in doubt (mitcad#5917).
const V_CARVE_AMBIGUOUS: &str = "Overlapping outlines of the picked sketch curves have outlines nested with them that could be holes or areas, so they are left out together: weld the overlapping ones into one with Merge Regions in their sketch.";

/// The closed chains of picked sketch curves a Pocket, a Contour or a
/// V-Carve leaves out (mitcad#5835, mitcad#5917), by their index in
/// `chains`: those that cross themselves or another, and every closed
/// chain nested with one of those (inside it or around it), so that a
/// counter of a letter left out is not cut as an area of its own. Why goes
/// to `notes`, once for each reason.
///
/// With `overlaps` (a V-Carve's), outlines that cross each other but not
/// themselves are kept, each carved within its own outline (a font's
/// overlapping strokes, as Check Sketch's V-Carve Overlaps tells them),
/// when their nesting is clear: an even number of outlines round them,
/// and every outline inside them inside one of them only. Else the
/// overlapping set is left out together.
fn crossing_chains(chains: &[Chain], overlaps: bool, notes: &mut Vec<String>) -> BTreeSet<usize> {
    let closed: Vec<usize> = (0..chains.len())
        .filter(|i| chains[*i].contour.closed)
        .collect();
    let contour = |k: usize| &chains[closed[k]].contour;
    let inside =
        |inner: usize, outer: usize| contour(outer).encloses(contour(inner), outline::JOIN);
    let points: Vec<Vec<[f64; 2]>> = closed
        .iter()
        .map(|i| outline_points(&chains[*i].contour))
        .collect();
    let n = points.len();
    let itself: Vec<bool> = points.iter().map(|p| polyline_crosses_itself(p)).collect();
    // The outlines that cross each other, in sets joined by crossings.
    let mut set: Vec<usize> = (0..n).collect();
    fn root(set: &mut [usize], mut k: usize) -> usize {
        while set[k] != k {
            set[k] = set[set[k]];
            k = set[k];
        }
        k
    }
    let mut crossed = vec![false; n];
    for a in 0..n {
        for b in a + 1..n {
            if polylines_cross(&points[a], &points[b]) {
                crossed[a] = true;
                crossed[b] = true;
                let (ra, rb) = (root(&mut set, a), root(&mut set, b));
                set[ra] = rb;
            }
        }
    }
    let roots: Vec<usize> = (0..n).map(|k| root(&mut set, k)).collect();
    let mut left: BTreeSet<usize> = (0..n).filter(|k| itself[*k]).collect();
    let mut each_other = false;
    let mut ambiguous = false;
    for r in 0..n {
        let members: Vec<usize> = (0..n).filter(|k| roots[*k] == r && crossed[*k]).collect();
        if members.is_empty() {
            continue;
        }
        let clean = !members.iter().any(|k| itself[*k]);
        let clear = clean && overlaps && {
            // The outlines round each of them: the same count, even.
            let around: Vec<usize> = members
                .iter()
                .map(|m| {
                    (0..n)
                        .filter(|j| !members.contains(j) && inside(*m, *j))
                        .count()
                })
                .collect();
            let even = around
                .iter()
                .all(|a| *a == around[0] && a.is_multiple_of(2));
            // An outline inside them is inside one of them only.
            even && (0..n)
                .filter(|j| !members.contains(j))
                .all(|j| members.iter().filter(|m| inside(j, **m)).count() <= 1)
        };
        if clear {
            continue;
        }
        left.extend(members.iter().copied());
        // A V-Carve's set with one crossing itself is told by that.
        if clean && overlaps {
            ambiguous = true;
        } else {
            each_other = true;
        }
    }
    if left.is_empty() {
        return BTreeSet::new();
    }
    let any_itself = itself.iter().any(|s| *s);
    // The outlines nested with one left out go with it, and those that
    // cross it.
    loop {
        let before = left.len();
        for k in 0..n {
            if left.contains(&k) {
                continue;
            }
            let nested = left
                .iter()
                .any(|j| inside(k, *j) || inside(*j, k) || (crossed[k] && roots[k] == roots[*j]));
            if nested {
                left.insert(k);
            }
        }
        if left.len() == before {
            break;
        }
    }
    if any_itself {
        notes.push(CROSSES_ITSELF.to_owned());
    }
    if each_other && !overlaps {
        notes.push(CROSS_EACH_OTHER.to_owned());
    }
    if ambiguous {
        notes.push(V_CARVE_AMBIGUOUS.to_owned());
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

/// A toolpath as `cam_toolpaths` gives it: whole, or without `moves` only
/// their number in the list's place (mitcad#6622).
fn toolpath_json(toolpath: &engine::toolpath::Toolpath, moves: bool) -> Value {
    if moves {
        json!(toolpath)
    } else {
        json!({"moves": toolpath.moves.len()})
    }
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

/// The fingerprints of a setup's operations found so far, by id.
#[derive(Default)]
pub(crate) struct Prints {
    found: BTreeMap<u32, u128>,
    /// With the setup's patterns whole in every operation's, as they were
    /// before an operation left out where its copies are (mitcad#7227): to
    /// know the operations generated then ([`CamOps::cam_state`]).
    whole_patterns: bool,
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

/// The most nodes of the stock's top a Slot Feedrate looks at.
const SLOT_STOCK_NODES: usize = 1_000_000;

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
/// is about one, where `frame` puts it in the model, and with the engine's
/// detail for agents and the log.
fn placed_refusal(e: CamError, frame: Option<&WorkFrame>) -> String {
    match (e.at, frame) {
        (Some(at), Some(frame)) => {
            let detail = format!(
                "{} At work X {:.3}, Y {:.3}, Z {:.3}.",
                e.detail.as_ref().unwrap_or(&e.message),
                at[0],
                at[1],
                at[2]
            );
            crate::notice::placed(
                e.message,
                crate::notice::NoticePlace::point(frame.to_model(at)),
                detail,
            )
        }
        _ => match e.detail {
            Some(detail) => crate::notice::said(e.message, detail),
            None => e.message,
        },
    }
}

/// What an operation tells about the place `at` (work coordinates) as text:
/// `message` for the person, its place shown in the view, `detail` with the
/// coordinates for agents and the log (mitcad#6644; a refusal's is
/// [`placed_refusal`]).
fn placed_note(message: String, detail: String, at: [f64; 3], frame: &WorkFrame) -> String {
    crate::notice::placed(
        message,
        crate::notice::NoticePlace::point(frame.to_model(at)),
        detail,
    )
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

// What an operation's empty fields work out to, shared by its toolpath
// and the operation panels' Auto values (`cam_operation_auto`,
// mitcad#2813, `cam/auto_values.rs`).

/// Where an operation's cut starts and its tool travels (work Z).
#[derive(Debug, Clone, Copy)]
pub(crate) struct OpLevels {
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
/// cuts flat, `tip`: the diameter of a tapered mill's ball tip).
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

/// The least helix of Adaptive Clearing when Minimum Ramp Diameter is empty:
/// a fifth of the tool (the engine's own in 3D).
fn default_min_ramp(diameter: f64) -> ToolShare {
    ToolShare {
        value: 0.2 * diameter,
        of: "diameter",
        share: 0.2,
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
    let end = match tool.shape {
        engine::tool::ToolShape::TaperedBall { .. } => "tip",
        _ => "diameter",
    };
    match kind {
        OperationKind::Facing { .. } => {
            Some(of("diameter", tool.diameter, face::DEFAULT_STEPOVER_SHARE))
        }
        OperationKind::Pocket
        | OperationKind::VCarveClearance { .. }
        | OperationKind::Inlay {
            walls: crate::cam::InlayWallKind::Straight,
            ..
        }
        | OperationKind::HorizontalFinish => Some(of(
            "flat",
            tool.flat_width(),
            pocket::DEFAULT_STEPOVER_SHARE,
        )),
        // A helical bore's helices as a pocket's loops (mitcad#6014).
        OperationKind::HelicalBore { .. } => Some(of(
            "flat",
            tool.flat_width(),
            pocket::DEFAULT_STEPOVER_SHARE,
        )),
        // 3D roughing's pockets are spaced for the tool's whole diameter, a
        // tapered mill's for its ball tip.
        OperationKind::Roughing3d {
            adaptive: false, ..
        } => Some(of(end, tool.end_diameter(), pocket::DEFAULT_STEPOVER_SHARE)),
        OperationKind::RasterFinish { .. } | OperationKind::RoundFinish { .. } => {
            Some(of(end, tool.end_diameter(), raster::DEFAULT_STEPOVER_SHARE))
        }
        OperationKind::Texture {
            picked_curves: false,
            ..
        } => Some(of(
            "diameter",
            tool.diameter,
            mitcad_cam::ops::texture::DEFAULT_STEPOVER_SHARE,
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

/// A setup without Bodies machines every body but the stock's, and there is
/// no other.
const ONLY_THE_STOCK: &str = "The setup's only body is its stock, so nothing is left to machine: pick the part in the setup's Bodies.";

/// The bodies could not be cut to check a 2D Chamfer's cone.
const CHAMFER_UNCUT: &str = "The part cannot be cut to check the chamfer mill against it.";

/// A 2D Chamfer's Chamfer Width when left out (mm).
pub(crate) const CHAMFER_WIDTH: f64 = 0.5;

/// A 2D Chamfer's Chamfer Tip Offset when left out, for a sharp tip (mm).
pub(crate) const CHAMFER_TIP_OFFSET: f64 = 0.5;

/// A flipped outline past a Contour's outlines (mitcad#3018).
const FLIPPED_PAST: &str =
    "A flipped outline is not one of the contour's outlines: take it out of Flipped Outlines.";

/// A Helical Bore's Ramping Angle when neither it nor the Pitch is given
/// (degrees, mitcad#6014).
pub(crate) const BORE_ANGLE: f64 = 3.0;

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
pub(crate) struct MilledOperation {
    program: ProgramOp,
    bottom: Option<ResolvedBottom>,
    /// What the operation left unused, in words (an entry position by an
    /// open outline, LK5a).
    notes: Vec<String>,
}

/// One operation of a setup as computed.
#[derive(Debug, Clone)]
pub(crate) struct Computed {
    id: u32,
    name: String,
    fingerprint: u128,
    /// None for a suppressed operation.
    result: Option<Result<MilledOperation, String>>,
}

/// What [`Document::compute_cam_setup`] gives.
pub(crate) struct SetupRun<'a> {
    frame: Result<SetupFrame, String>,
    machine: Option<&'a CamMachine>,
    operations: Vec<Computed>,
}

/// Adaptive Clearing's Rest Machining before any other operation.
const REST_AFTER_NONE: &str = "Rest Machining: no operation comes before this one, so the whole \
     area is cleared.";
/// Adaptive Clearing's Rest Machining where nothing was left.
const REST_NOTHING: &str = "Rest Machining: the operations before left nothing here for this tool \
     to cut.";

fn areas(n: usize) -> String {
    match n {
        1 => "1 area".to_owned(),
        n => format!("{n} areas"),
    }
}

/// 3D Adaptive Clearing's areas too small for its tool.
fn left_narrow(n: usize) -> String {
    format!(
        "Left uncut: {} too narrow for this tool to go down into and clear within its load. \
         Clear them with a smaller tool.",
        areas(n)
    )
}

/// 3D Adaptive Clearing's places where a cut would go over its load.
fn left_tight(n: usize) -> String {
    let places = match n {
        1 => "1 place".to_owned(),
        n => format!("{n} places"),
    };
    format!(
        "Left uncut: {places} so tight that the cut would go over the load. Clear them with a smaller tool."
    )
}

/// 3D Adaptive Clearing's floors too small for a level of their own, and
/// the metal on them, without Fine Stepdown.
fn left_on_floors(floors: &[([f64; 3], f64)]) -> Option<String> {
    let most = floors.iter().map(|f| f.1).max_by(f64::total_cmp)?;
    let on = match floors.len() {
        1 => "1 floor".to_owned(),
        n => format!("{n} floors"),
    };
    Some(format!(
        "Up to {most:.1} mm of metal stays on {on} too small for a level of its own. Tick Fine \
         Stepdown to take it down in steps, or clear it before the finishing."
    ))
}

/// 3D Adaptive Clearing's levels down floors with a little fall, put farther
/// apart than it would like, as they would be too many.
fn farther_apart(by: Option<f64>) -> Option<String> {
    by.map(|by| {
        format!(
            "Up to {by:.2} mm of metal stays on floors with a little fall: levels closer to each \
             other would be more than 500. Use a larger tool, or clear those floors in an \
             operation of their own."
        )
    })
}

/// Adds `note` to an operation's notes, unless it says so already.
fn told_once(notes: &mut Vec<String>, note: &str) {
    if !notes.iter().any(|n| n == note) {
        notes.push(note.to_owned());
    }
}

/// A level of 3D Roughing with Adaptive Clearing too large for the grid its
/// load is measured on ([`NOT_MEASURED`]), with the way out that one has not:
/// the levels deepest first.
const NOT_MEASURED_3D: &str = "An area is too large for this tool's load to be measured: it is planned for the load set, but not checked, and places where the tool goes straight down or leaves metal are not told. Use 3D Adaptive Clearing, which measures large areas too and cuts the deepest level first, or use a larger tool, or clear the area in parts.";

/// An Adaptive Clearing's area too large for the grid its load is measured on.
const NOT_MEASURED: &str = "An area is too large for this tool's load to be measured: it is planned for the load set, but not checked, and places where the tool goes straight down or leaves metal are not told. Use a larger tool, or clear the area in parts.";

/// Adaptive Clearing's areas it would refuse to clear, with the refusal.
fn left_for_why(n: usize, why: &str) -> String {
    format!("Left uncut: {}. {why}", areas(n))
}

const PREDRILL_POINT: &str =
    "A predrill position is a point: pick a hole's edge, a vertex or a sketch point.";

/// What became of a Predrill Position over the areas of its operation.
enum Drilled {
    /// In none of the areas yet.
    Elsewhere,
    /// The tool goes straight down there: its diameter, and the deepest it
    /// goes.
    Used { wide: f64, down: f64 },
    /// In an area, and why the tool does not go down there.
    Unused(&'static str),
}

impl Drilled {
    /// The area `op`, cleared by `path`, from outside the stock or not.
    fn at(
        &mut self,
        op: &PocketOp,
        path: &Toolpath,
        tool: &engine::Tool,
        p: [f64; 2],
        outside: bool,
    ) {
        let here = |to: [f64; 3]| (to[0] - p[0]).hypot(to[1] - p[1]) < 1e-6;
        let down = path.moves.windows(2).any(|w| {
            let (from, to) = (w[0].to(), w[1].to());
            here(from) && here(to) && to[2] < from[2] && to[2] < op.depths.top
        });
        if down && !outside {
            let bottom = op.depths.bottom;
            *self = Drilled::Used {
                wide: tool.diameter,
                down: match *self {
                    Drilled::Used { down, .. } => down.min(bottom),
                    _ => bottom,
                },
            };
        }
        let why = match outside {
            true => Some("the area is entered from outside the stock"),
            false => engine::ops::predrill_unused(op, tool, p),
        };
        self.unused(
            op,
            p,
            why.unwrap_or("the tool goes down elsewhere in the area"),
        );
    }

    /// Why not, where `p` is in the area `op` and used in no other.
    fn unused(&mut self, op: &PocketOp, p: [f64; 2], why: &'static str) {
        let inside =
            op.region.outer.contains(p) && !op.region.islands.iter().any(|i| i.contains(p));
        if inside && !matches!(self, Drilled::Used { .. }) {
            *self = Drilled::Unused(why);
        }
    }

    /// What is told of it. Of one used, the hole it needs: whether one was
    /// drilled there is not looked at, and without it the tool plunges into
    /// solid material. That one's place is where the tool goes down
    /// (mitcad#6644), of one not used the position itself at the height
    /// `top` (mitcad#6648).
    fn note(&self, p: [f64; 2], top: f64, frame: &WorkFrame) -> String {
        let round = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
        let (x, y) = (round(p[0]), round(p[1]));
        let why = match self {
            Drilled::Used { wide, down } => {
                let fine = |v: f64| (v * 100.0).round() / 100.0 + 0.0;
                let at = [p[0], p[1], *down];
                let (wide, down) = (fine(*wide), fine(*down));
                return placed_note(
                    format!(
                        "The tool goes straight down at a predrill position: drill a hole there \
                         first, at least {wide} mm wide and down to Z{down} mm."
                    ),
                    format!(
                        "The tool goes straight down at X{x} Y{y}: drill a hole there first, at \
                         least {wide} mm wide and down to Z{down}."
                    ),
                    at,
                    frame,
                );
            }
            Drilled::Unused(why) => why,
            Drilled::Elsewhere => "it is outside the areas",
        };
        placed_note(
            format!("A predrill position is not used: {why}."),
            format!("The predrill position at X{x} Y{y} is not used: {why}."),
            [p[0], p[1], top],
            frame,
        )
    }
}

/// An open pocket cleared from outside the stock though Stock Contours is not
/// ticked: the tool comes down beside the stock, where a jaw may be.
const FROM_OUTSIDE: &str = "Cleared from outside the stock on its open side: keep jaws and clamps \
     clear of it.";
/// A picked face's holes cut over, not gone round.
const HOLES_CUT_OVER: &str =
    "Holes in the floor are cleared over: nothing may stand in them, no clamping screw either.";

/// Where the shank, wider than the cutter, keeps a finishing off the part.
fn held_by_the_shank(
    surface: &engine::ops::Surface,
    tool: &engine::Tool,
    stock: [f64; 2],
    path: &Toolpath,
) -> Result<Option<String>, String> {
    let held = engine::ops::held_by_shank(surface, tool, stock, path).map_err(|e| e.message)?;
    // (Less is a corner the tool only passes.)
    Ok((held > 1.0).then(|| {
        format!(
            "The tool's shank is wider than its cutter: along {} mm of the cut it would touch the part, so the tool keeps off and leaves material there. A tool with a longer neck or a thinner shank gets closer.",
            held.round()
        )
    }))
}

/// Where Adaptive Clearing goes straight down to `z`, no helix fitting: how
/// many places, each a place of the note; the first one's X and Y are in the
/// detail for agents and the log (mitcad#6648).
fn goes_straight_down(at: &[[f64; 2]], z: f64, frame: &WorkFrame) -> Option<String> {
    let round = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
    let first = at.first()?;
    let (x, y) = (round(first[0]), round(first[1]));
    let message = match at.len() {
        1 => "The tool goes straight down into the material in 1 place: no helix fits there. \
              Set a Minimum Ramp Diameter to leave such an area for a smaller tool."
            .to_owned(),
        plural_count => format!(
            "The tool goes straight down into the material in {plural_count} places: no helix fits \
             there. Set a Minimum Ramp Diameter to leave such an area for a smaller tool."
        ),
    };
    let detail = match at.len() - 1 {
        0 => format!(
            "The tool goes straight down into the material at X{x} Y{y}: no helix fits there. \
             Set a Minimum Ramp Diameter to leave such an area for a smaller tool."
        ),
        1 => format!(
            "The tool goes straight down into the material at X{x} Y{y} and 1 more place: no helix \
             fits there. Set a Minimum Ramp Diameter to leave such an area for a smaller tool."
        ),
        plural_count => format!(
            "The tool goes straight down into the material at X{x} Y{y} and {plural_count} more \
             places: no helix fits there. Set a Minimum Ramp Diameter to leave such an area for a \
             smaller tool."
        ),
    };
    Some(crate::notice::said_at(
        message,
        detail,
        at.iter()
            .map(|p| crate::notice::NoticePlace::point(frame.to_model([p[0], p[1], z]))),
    ))
}

/// Where a ramp or a helix entry goes straight down (`at`, work
/// coordinates), the cut too short for either: how many places, each a
/// place of the note; the first one's X and Y are in the detail (GitHub
/// #2077).
fn too_short_to_ramp(at: &[[f64; 3]], frame: &WorkFrame) -> Option<String> {
    let round = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
    let first = at.first()?;
    let (x, y) = (round(first[0]), round(first[1]));
    let message = match at.len() {
        1 => "The tool goes straight down in 1 place: the cut is too short there for a ramp. \
              Use an end mill that cuts at its center."
            .to_owned(),
        plural_count => format!(
            "The tool goes straight down in {plural_count} places: the cut is too short there \
             for a ramp. Use an end mill that cuts at its center."
        ),
    };
    let detail = match at.len() - 1 {
        0 => format!(
            "The tool goes straight down at X{x} Y{y}: the cut is too short there for a ramp. \
             Use an end mill that cuts at its center."
        ),
        1 => format!(
            "The tool goes straight down at X{x} Y{y} and 1 more place: the cut is too short \
             there for a ramp. Use an end mill that cuts at its center."
        ),
        plural_count => format!(
            "The tool goes straight down at X{x} Y{y} and {plural_count} more places: the cut is \
             too short there for a ramp. Use an end mill that cuts at its center."
        ),
    };
    Some(crate::notice::said_at(
        message,
        detail,
        at.iter()
            .map(|p| crate::notice::NoticePlace::point(frame.to_model(*p))),
    ))
}

fn over_the_load(over: f64) -> Option<String> {
    (over > 0.0).then(|| {
        format!(
            "In a tight place the cut goes up to {:.0} % over the load set.",
            (100.0 * over).ceil()
        )
    })
}

/// Where the Minimum Cutting Radius left the tool no way to keep its load.
fn a_smaller_radius(radius: Option<f64>) -> Option<String> {
    radius.map(|r| {
        format!(
            "The Minimum Cutting Radius leaves no way to keep the load in places: {:.2} mm is \
             used there.",
            r
        )
    })
}

const NO_MACHINE: &str = "Choose a machine for the setup: the tools are in its tool library.";
const GONE_BODY: &str = "A body the operation reads is not in the design at the timeline marker.";
const NO_OUTLINES: &str =
    "The contour has no outlines: pick faces, profiles, edges or sketch curves.";
const NO_KIND: &str = "An operation needs its kind: Facing, Contour, Trace, Pocket, Adaptive Clearing, Rest Machining, Drill, Helical Bore, Thread Milling, Deburr, Texture, 3D Roughing, Raster Finishing, Waterline Finishing, Horizontal Finishing, Round Finishing, or on a lathe Turn Facing, Turn Roughing, Turn Finishing, Grooving, Parting Off or Threading.";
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

/// What the 3-axis operations' meshes are made within.
fn cam_surface_tolerance() -> MeshTolerance {
    MeshTolerance {
        deviation: CAM_SURFACE_DEVIATION,
        angle: 10.0_f64.to_radians(),
        face_triangles: 0,
        max_edge: 0.0,
    }
}

/// A lathe's own work zero asked of a mill's setup.
const LATHE_ZERO_ON_MILL: &str = "The front or back of the part and the front of the stock are \
                                  work zeros of a lathe: pick a stock point or a point.";

/// A flat face or a plane picked as a mill's work zero (mitcad#2761).
const LATHE_FACE_ZERO_ON_MILL: &str = "A flat face or a plane is a work zero of a lathe: on a mill \
                                       pick a vertex, a point or a circular edge's center.";

/// The tool `number` of the setup's machine.
fn setup_tool<'a>(cam: &'a CamState, setup: &CamSetup, number: u32) -> Option<&'a CamTool> {
    cam.machine(setup.machine.as_deref()?)?.tools.get(number)
}

/// Commands and queries of this file, on a document.
pub trait CamCommands<K: Kernel> {
    /// A setup's index by its id or name.
    fn cam_setup_index(&self, setup: &SetupRef) -> Result<usize, ModelError>;

    /// Adds a setup (`cam_setup_add`): the fields given, the rest by
    /// default (the design's only machine, when it keeps one). Returns its
    /// id.
    fn add_cam_setup(&mut self, input: CamSetupInput) -> Result<u32, ModelError>;

    /// The `cam_setup_work` query: the work (zero, axes and stock, as
    /// `cam_setups` gives a setup's `work`) a setup would have with the
    /// fields given, the design unchanged: a new setup's (`setup` left
    /// out) or an edited one's. The setup panel draws its work zero from
    /// it while it is open. Fields the setup would be refused for give
    /// `{"error", "refused": true}`; fields it would be kept with but
    /// cannot be machined with (a bar shorter than the part, no spindle
    /// axis, mitcad#2837) give the setup's own work `{"error"}`, as
    /// `cam_setups` would after OK. With it the Stock Material the setup
    /// would have (`stock_material`, `stock_material_now`, mitcad#7215); one
    /// of a library (`library_stock`) as it would be once copied in.
    fn cam_setup_work_json(
        &self,
        setup: Option<&SetupRef>,
        input: CamSetupInput,
        library_stock: Option<(LibraryKind, &Libraries, &str)>,
    ) -> Result<Value, ModelError>;

    /// Sets the fields given of a setup (`cam_setup_edit`). Changes of
    /// `visible` alone are its eye ([`Self::set_cam_setup_visible`]).
    fn edit_cam_setup(&mut self, setup: &SetupRef, input: CamSetupInput) -> Result<(), ModelError>;

    /// Shows or hides a setup's toolpaths (its eye in the Browser, kept in
    /// the design): one undo step, `Show Setup 1` or `Hide Setup 1`, as a
    /// body's eye is; none when nothing changes. Not checked otherwise: a
    /// setup whose references are gone still shows and hides, and no
    /// toolpath goes out of date.
    fn set_cam_setup_visible(&mut self, setup: &SetupRef, visible: bool) -> Result<(), ModelError>;

    /// Deletes a setup with its operations (`cam_setup_delete`).
    fn delete_cam_setup(&mut self, setup: &SetupRef) -> Result<(), ModelError>;

    /// Moves a setup to a place in the order (`cam_setup_move`; past the
    /// end: last).
    fn move_cam_setup(&mut self, setup: &SetupRef, index: usize) -> Result<(), ModelError>;

    /// Adds an operation to a setup (`cam_operation_add`; `index` its
    /// place, last when left out). Returns its id.
    fn add_cam_operation(
        &mut self,
        setup: &SetupRef,
        input: CamOperationInput,
        index: Option<usize>,
    ) -> Result<u32, ModelError>;

    /// Sets the fields given of an operation (`cam_operation_edit`), and
    /// moves it into `setup` (last there) when that is another one than its
    /// own: only the operation as it will be is checked, in the setup it
    /// goes into, so its tool and its points profile may be that setup's.
    /// The points profile it followed stays behind; Router Edge milling
    /// given no tool takes its bit from the new setup's machine.
    fn edit_cam_operation(
        &mut self,
        operation: u32,
        setup: Option<&SetupRef>,
        input: CamOperationInput,
    ) -> Result<(), ModelError>;

    /// Shows or hides an operation's toolpath (its eye in the Browser, S4b,
    /// kept in the design): one undo step, `Show Adaptive 1` or `Hide
    /// Adaptive 1`, as a setup's eye is. Not checked otherwise, and no
    /// toolpath goes out of date.
    fn set_cam_operation_visible(
        &mut self,
        operation: u32,
        visible: bool,
    ) -> Result<(), ModelError>;

    /// Deletes an operation (`cam_operation_delete`).
    fn delete_cam_operation(&mut self, operation: u32) -> Result<(), ModelError>;

    /// Moves an operation to a place in its setup's order, or into another
    /// setup (`cam_operation_move`; past the end: last). Into another setup
    /// it leaves its points profile behind, as a copy does. Returns
    /// `needs_picks`: its name when it followed one, else nothing.
    fn move_cam_operation(
        &mut self,
        operation: u32,
        setup: Option<&SetupRef>,
        index: usize,
    ) -> Result<Value, ModelError>;

    /// A copy of an operation right after it in its setup
    /// (`cam_operation_duplicate`, mitcad#3019): its saved values and
    /// references, a new id, the name with the next free number (" (2)",
    /// " (3)" when that is taken; a copy of a copy numbers from the same
    /// name), not generated yet. Returns the copy's id.
    fn duplicate_cam_operation(&mut self, operation: u32) -> Result<u32, ModelError>;

    /// [`Self::duplicate_cam_operation`], the copy put into `setup` (its
    /// own when none) at `index` (past the end: last; none: right after
    /// it), as [`Self::copy_cam_operations`] puts it there. A copy in its
    /// operation's setup follows the operation that one follows, and its
    /// points profile; in another setup it follows none.
    fn duplicate_cam_operation_to(
        &mut self,
        operation: u32,
        setup: Option<&SetupRef>,
        index: Option<usize>,
    ) -> Result<u32, ModelError>;

    /// Puts a machine with its tool library into the design
    /// (`cam_machine_put`), replacing the one of its id.
    fn put_cam_machine(&mut self, machine: CamMachine) -> Result<(), ModelError>;

    /// Takes a machine out of the design (`cam_machine_delete`); refused
    /// while a setup uses it.
    fn delete_cam_machine(&mut self, id: &str) -> Result<(), ModelError>;

    /// Puts a tool into a machine's tool library (`cam_tool_put`),
    /// replacing the one of its number. Lengths may be given with units.
    /// Returns the tool as kept.
    fn put_cam_tool(
        &mut self,
        machine: &str,
        tool: &CamToolInput,
    ) -> Result<crate::cam::CamTool, ModelError>;

    /// Takes a tool out of a machine's library (`cam_tool_delete`).
    fn delete_cam_tool(&mut self, machine: &str, number: u32) -> Result<(), ModelError>;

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
    fn generate_cam(&mut self, setup: Option<&SetupRef>) -> Result<Value, ModelError>;

    /// [`Self::generate_cam`], of some operations of one milling setup when
    /// `operations` is given (idea C3: Generate on an operation): each with
    /// every earlier operation of the setup, which it may follow (kept
    /// toolpaths cost nothing); the later ones are not computed and go out
    /// of date where they follow it. The checks then see that part of the
    /// program only (`checks_partial`): Simulate and Post check it whole.
    fn generate_cam_operations(
        &mut self,
        setup: Option<&SetupRef>,
        operations: Option<&[u32]>,
    ) -> Result<Value, ModelError>;

    /// Whether an operation is up to date that would not be with another
    /// version of `body`, were its shape the same: one that reads the body,
    /// and not only its box, as a setup's stock does.
    fn cam_holds_version(&self, body: BodyUid) -> bool;

    /// The `cam_setups` query: every setup (see [`Self::cam_setup_json`])
    /// and the design's machines (`{id, name, controller, tools}`).
    fn cam_setups_json(&self) -> Value;

    /// The `cam_operations` query: a setup's operations with their states.
    fn cam_operations_json(&self, setup: &SetupRef) -> Result<Value, ModelError>;

    /// The `cam_toolpaths` query: a setup's toolpaths computed now (all
    /// operations, or `operations`), in work coordinates with the work
    /// frame to place them; per operation its `toolpath` (`moves`),
    /// `tool`, `cut_length`, `duration`, `bounds` or `error`; the machine
    /// check's `findings` of the operations that computed, with
    /// `checks_partial` when an operation failed (mitcad#5405). Milling
    /// setups also report `spatial_checks_skipped`.
    ///
    /// Without `moves` (mitcad#6622) each `toolpath`'s `moves` is their
    /// number and no list of moves is written; the checks do not run, so
    /// there are no `findings` and no `checks_partial`.
    fn cam_toolpaths_json(
        &self,
        setup: &SetupRef,
        operations: Option<&[u32]>,
        moves: bool,
    ) -> Result<Value, ModelError>;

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
    /// setup's program last posted is the whole one). With `gate.after`,
    /// those operations are taken as cut before it in place of the setup's
    /// earlier ones (a file of `cam_post_split`). Every operation
    /// named is the whole program.
    ///
    /// With `gate.check` a milling program is checked first as Simulate
    /// checks it (the post gate, H8, `post_gate`): with problems,
    /// `{blocked, message, checks}` and no text, unless
    /// `gate.write_anyway`; then the text lists them at its start and the
    /// answer has `checks`. Without either, written as before.
    fn cam_post_json(
        &self,
        setup: &SetupRef,
        dialect: Option<&str>,
        units: Option<engine::Units>,
        operations: Option<&[u32]>,
        copies: Option<&[u32]>,
        gate: &crate::cam::simulate::PostGate,
    ) -> Result<Value, ModelError>;

    /// The `cam_machines` query: the design's machines with their tool
    /// libraries and the setups that use each.
    fn cam_machines_json(&self) -> Value;

    /// The `cam_library` query: the machines of the user's and the
    /// project's library (`project` the project's folder), and what could
    /// not be read.
    fn cam_library_json(&self, project: Option<&Path>) -> Value;

    /// Copies one of MitCad's example machines with its tools into the
    /// design (`cam_machine_from_library` with `library` `examples`,
    /// mitcad#2901), as `id` there unless `as_id` is given; replaces the
    /// design's machine of that id. The copy is the design's to edit, its
    /// origin the example. Returns the id.
    fn copy_cam_example_machine(
        &mut self,
        id: &str,
        as_id: Option<&str>,
    ) -> Result<String, ModelError>;

    /// The `cam_library_machine` query of an example machine
    /// (mitcad#2901): `{library, id, version, path (none), machine}`.
    fn cam_example_machine_json(&self, id: &str) -> Result<Value, ModelError>;

    /// Copies a library's machine with its tools into the design
    /// (`cam_machine_from_library`), as `id` there unless `as_id` is
    /// given; replaces the design's machine of that id. Returns the id.
    fn copy_cam_machine_from_library(
        &mut self,
        library_kind: CamLibrary,
        id: &str,
        project: Option<&Path>,
        as_id: Option<&str>,
    ) -> Result<String, ModelError>;

    /// Saves the design's machine with its tools into the user's or the
    /// project's library (`cam_machine_to_library`) as `as_id` (its own id
    /// when left out), the next version of that file; the design's copy
    /// then names it as its origin (an undo step, `Save CAM Machine`; the
    /// file stays). Returns the file and the version.
    fn save_cam_machine_to_library(
        &mut self,
        machine: &str,
        library_kind: CamLibrary,
        project: Option<&Path>,
        as_id: Option<&str>,
    ) -> Result<(PathBuf, u32), ModelError>;
}

impl<K: Kernel> CamCommands<K> for Document<K> {
    fn cam_setup_index(&self, setup: &SetupRef) -> Result<usize, ModelError> {
        let setups = &self.state().cam.setups;
        match setup {
            SetupRef::Id(id) => setups.iter().position(|s| s.id == *id),
            SetupRef::Name(name) => setups
                .iter()
                .position(|s| s.name.trim().eq_ignore_ascii_case(name.trim())),
        }
        .ok_or_else(|| invalid("There is no such CAM setup."))
    }

    fn add_cam_setup(&mut self, input: CamSetupInput) -> Result<u32, ModelError> {
        let mut cam = self.state().cam.clone();
        if cam.setups.len() >= MAX_SETUPS {
            return Err(invalid(format!(
                "A design has at most {MAX_SETUPS} setups."
            )));
        }
        let id = cam.take_id();
        let mut setup = Self::new_cam_setup(&cam, id);
        let chosen = input.stock_material.is_some();
        self.with_stock_choice(input)?.apply(&mut setup);
        crate::cam::check_dialect(setup.dialect.as_deref()).map_err(invalid)?;
        self.check_cam_setup(&cam, &setup)?;
        // From the body, unless the command chose (mitcad#7215); a lathe's
        // setups have no Stock Material.
        if !chosen && !self.cam_on_lathe(&setup) {
            setup.stock_material = Some(self.new_stock(&setup));
        }
        cam.setups.push(setup);
        self.commit_cam(cam, "Add CAM Setup", id)
    }

    fn cam_setup_work_json(
        &self,
        setup: Option<&SetupRef>,
        input: CamSetupInput,
        library_stock: Option<(LibraryKind, &Libraries, &str)>,
    ) -> Result<Value, ModelError> {
        let cam = &self.state().cam;
        let mut edited = match setup {
            Some(setup) => cam.setups[self.cam_setup_index(setup)?].clone(),
            None => Self::new_cam_setup(cam, 0),
        };
        // A dialect is checked when it is set, as the commands check it.
        let dialect = match &input.dialect {
            Some(dialect) => crate::cam::check_dialect(dialect.as_deref()).map_err(invalid),
            None => Ok(()),
        };
        let chosen = input.stock_material.is_some();
        let patterns = input.patterns.is_some();
        input.apply(&mut edited);
        // What a new setup of these fields starts with (mitcad#7215).
        if setup.is_none() && !chosen && !self.cam_on_lathe(&edited) {
            edited.stock_material = Some(self.new_stock(&edited));
        }
        let mut rows = None;
        let work = match dialect.and_then(|()| self.check_cam_setup(cam, &edited)) {
            Err(e) => json!({"error": e.to_string(), "refused": true}),
            Ok(()) if self.cam_on_lathe(&edited) => {
                Self::turn_frame_json(&self.turn_frame(&edited))
            }
            Ok(()) => {
                let frame = self.cam_setup_frame(&edited);
                if let (true, Ok(sf)) = (patterns, &frame) {
                    let row = |pattern: &crate::cam::CamPattern| {
                        let mut row = json!(pattern);
                        self.cam_pattern_row(&edited, pattern, sf, &mut row);
                        row
                    };
                    rows = Some(edited.patterns.iter().map(row).collect::<Vec<Value>>());
                }
                Self::cam_frame_json(&frame)
            }
        };
        let mut found = json!({
            "work": work,
            "stock_material": self.stock_choice(&edited),
            "stock_material_now": match library_stock {
                Some((library, libraries, id)) => {
                    self.library_stock_json(&edited, libraries, library, id)?
                }
                None => self.stock_material_json(&edited),
            },
        });
        if let Some(rows) = rows {
            found["patterns"] = json!(rows);
        }
        Ok(found)
    }

    fn edit_cam_setup(&mut self, setup: &SetupRef, input: CamSetupInput) -> Result<(), ModelError> {
        if let Some(visible) = input.only_visibility() {
            return self.set_cam_setup_visible(setup, visible);
        }
        let index = self.cam_setup_index(setup)?;
        let mut cam = self.state().cam.clone();
        let mut edited = cam.setups[index].clone();
        // A dialect is checked when it is set: one the design was read with
        // stays through other edits (mitcad#2531).
        if let Some(dialect) = &input.dialect {
            crate::cam::check_dialect(dialect.as_deref()).map_err(invalid)?;
        }
        self.with_stock_choice(input)?.apply(&mut edited);
        // A points profile in use stays (mitcad#2817): its operations named.
        crate::cam::check_profiles_kept(&cam.setups[index], &edited).map_err(invalid)?;
        self.check_cam_setup(&cam, &edited)?;
        cam.setups[index] = edited;
        self.commit_cam(cam, "Edit CAM Setup", ())
    }

    fn set_cam_setup_visible(&mut self, setup: &SetupRef, visible: bool) -> Result<(), ModelError> {
        let index = self.cam_setup_index(setup)?;
        let mut cam = self.state().cam.clone();
        let label = format!(
            "{} {}",
            if visible { "Show" } else { "Hide" },
            cam.setups[index].name
        );
        cam.setups[index].visible = visible;
        self.commit_cam(cam, &label, ())
    }

    fn delete_cam_setup(&mut self, setup: &SetupRef) -> Result<(), ModelError> {
        let index = self.cam_setup_index(setup)?;
        let mut cam = self.state().cam.clone();
        let removed = cam.setups.remove(index);
        // With the program last posted for it (mitcad#2838).
        cam.posted.retain(|p| p.setup != removed.id);
        self.commit_cam(cam, "Delete CAM Setup", ())
    }

    fn move_cam_setup(&mut self, setup: &SetupRef, index: usize) -> Result<(), ModelError> {
        let from = self.cam_setup_index(setup)?;
        let mut cam = self.state().cam.clone();
        let moved = cam.setups.remove(from);
        let to = index.min(cam.setups.len());
        cam.setups.insert(to, moved);
        self.commit_cam(cam, "Move CAM Setup", ())
    }

    fn add_cam_operation(
        &mut self,
        setup: &SetupRef,
        input: CamOperationInput,
        index: Option<usize>,
    ) -> Result<u32, ModelError> {
        let s = self.cam_setup_index(setup)?;
        let mut cam = self.state().cam.clone();
        if cam.setups[s].operations.len() >= MAX_OPERATIONS {
            return Err(invalid(format!(
                "A setup has at most {MAX_OPERATIONS} operations."
            )));
        }
        let mut kind = input.kind.clone().ok_or_else(|| invalid(NO_KIND))?;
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
        kind.settle_turn_cycle(setup_tool(&cam, &cam.setups[s], tool));
        let id = cam.take_id();
        let count = cam.setups[s]
            .operations
            .iter()
            .filter(|o| o.kind.id() == kind.id() && o.kind.words() == kind.words())
            .count()
            + 1;
        let name = format!("{} {count}", kind.words());
        let mut op = self.new_cam_operation(&cam.setups[s], id, name, kind, tool);
        input.apply(&mut op);
        typed_text::read_font_files(&mut op).map_err(invalid)?;
        op.threads_told = op.kind.selects_by_thread();
        op.kind
            .settle_turn_cycle(setup_tool(&cam, &cam.setups[s], op.tool));
        self.check_cam_operation(&cam, &cam.setups[s], &op)?;
        self.cam_check_flips(&cam.setups[s], &op)?;
        let operations = &mut cam.setups[s].operations;
        let at = index.unwrap_or(operations.len()).min(operations.len());
        operations.insert(at, op);
        self.commit_cam(cam, "Add CAM Operation", id)
    }

    fn edit_cam_operation(
        &mut self,
        operation: u32,
        setup: Option<&SetupRef>,
        input: CamOperationInput,
    ) -> Result<(), ModelError> {
        let (s, o) = self.cam_operation_index(operation)?;
        let target = match setup {
            Some(setup) => self.cam_setup_index(setup)?,
            None => s,
        };
        if target == s
            && let Some(visible) = input.only_visibility()
        {
            return self.set_cam_operation_visible(operation, visible);
        }
        let mut cam = self.state().cam.clone();
        let mut edited = cam.setups[s].operations[o].clone();
        if target != s {
            if cam.setups[target].operations.len() >= MAX_OPERATIONS {
                return Err(invalid(format!(
                    "A setup has at most {MAX_OPERATIONS} operations."
                )));
            }
            // A profile's id is its own setup's: the target's profile of
            // the same id is another contour (mitcad#6641).
            if let Some(turning) = &mut edited.turning {
                turning.profile = None;
            }
        }
        // A Contour's flipped outlines follow their outlines through a
        // change of the picks (mitcad#3018, `contour_sides`).
        let flips_given = input.flipped_outlines.is_some();
        let inputs_given = input.inputs.is_some();
        let tool_given = input.tool.is_some();
        let by_thread = edited.kind.selects_by_thread();
        input.apply(&mut edited);
        // (Same Thread chosen now finds what it finds: nothing to tell.)
        edited.threads_told =
            edited.kind.selects_by_thread() && (edited.threads_told || !by_thread);
        if inputs_given {
            typed_text::read_font_files(&mut edited).map_err(invalid)?;
        }
        // Router Edge milling takes its Router Edge's bit from the machine
        // it goes to, as a new one does: its number there is that
        // machine's own (mitcad#6642).
        if target != s
            && !tool_given
            && let OperationKind::RouterEdge { feature, .. } = &edited.kind
        {
            let machine = cam.setups[target]
                .machine
                .as_deref()
                .and_then(|m| cam.machine(m));
            edited.tool = self.cam_router_tool(*feature, machine).map_err(invalid)?;
        }
        edited
            .kind
            .settle_turn_cycle(setup_tool(&cam, &cam.setups[target], edited.tool));
        self.cam_edited_flips(
            &cam.setups[target],
            &cam.setups[s].operations[o],
            &mut edited,
            flips_given,
        )?;
        self.check_cam_operation(&cam, &cam.setups[target], &edited)?;
        self.cam_check_flips(&cam.setups[target], &edited)?;
        if target == s {
            cam.setups[s].operations[o] = edited;
        } else {
            // The manual G-code after it stays where it was, and it leaves
            // its pattern, as a move into another setup does.
            cam.setups[s].operation_leaves(o);
            cam.setups[s].operations.remove(o);
            cam.setups[target].operations.push(edited);
        }
        self.commit_cam(cam, "Edit CAM Operation", ())
    }

    fn set_cam_operation_visible(
        &mut self,
        operation: u32,
        visible: bool,
    ) -> Result<(), ModelError> {
        let (s, o) = self.cam_operation_index(operation)?;
        let mut cam = self.state().cam.clone();
        let op = &mut cam.setups[s].operations[o];
        let label = format!("{} {}", if visible { "Show" } else { "Hide" }, op.name);
        op.visible = visible;
        self.commit_cam(cam, &label, ())
    }

    fn delete_cam_operation(&mut self, operation: u32) -> Result<(), ModelError> {
        let (s, o) = self.cam_operation_index(operation)?;
        let mut cam = self.state().cam.clone();
        // The manual G-code after it stays where it was (mitcad#2506).
        cam.setups[s].operation_leaves(o);
        cam.setups[s].operations.remove(o);
        self.commit_cam(cam, "Delete CAM Operation", ())
    }

    fn move_cam_operation(
        &mut self,
        operation: u32,
        setup: Option<&SetupRef>,
        index: usize,
    ) -> Result<Value, ModelError> {
        let (s, o) = self.cam_operation_index(operation)?;
        let target = match setup {
            Some(setup) => self.cam_setup_index(setup)?,
            None => s,
        };
        let mut cam = self.state().cam.clone();
        // Into another setup, the manual G-code after it stays where it
        // was; within its setup it moves with it (mitcad#2506).
        if target != s {
            cam.setups[s].operation_leaves(o);
        }
        let mut moved = cam.setups[s].operations.remove(o);
        let mut needs_picks: Vec<String> = Vec::new();
        if target != s {
            if cam.setups[target].operations.len() >= MAX_OPERATIONS {
                return Err(invalid(format!(
                    "A setup has at most {MAX_OPERATIONS} operations."
                )));
            }
            if moved.leave_profile() {
                needs_picks.push(moved.name.clone());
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
        let answer = json!({"needs_picks": needs_picks});
        self.commit_cam(cam, "Move CAM Operation", answer)
    }

    fn duplicate_cam_operation(&mut self, operation: u32) -> Result<u32, ModelError> {
        self.duplicate_cam_operation_to(operation, None, None)
    }

    fn duplicate_cam_operation_to(
        &mut self,
        operation: u32,
        setup: Option<&SetupRef>,
        index: Option<usize>,
    ) -> Result<u32, ModelError> {
        let (s, _) = self.cam_operation_index(operation)?;
        let target = match setup {
            Some(setup) => self.cam_setup_index(setup)?,
            None => s,
        };
        let mut cam = self.state().cam.clone();
        let pasted = self.copy_cam_operations(&mut cam, &[operation], target, index, false)?;
        self.commit_cam(cam, "Duplicate CAM Operation", pasted.made[0])
    }

    fn put_cam_machine(&mut self, machine: CamMachine) -> Result<(), ModelError> {
        let mut cam = self.state().cam.clone();
        self.keep_cam_machine(&mut cam, machine)?;
        self.commit_cam(cam, "Set CAM Machine", ())
    }

    fn delete_cam_machine(&mut self, id: &str) -> Result<(), ModelError> {
        let mut cam = self.state().cam.clone();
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

    fn put_cam_tool(
        &mut self,
        machine: &str,
        tool: &CamToolInput,
    ) -> Result<crate::cam::CamTool, ModelError> {
        let index = self.cam_machine_index(machine)?;
        let keep_rows = tool.cutting_data.is_none();
        let keep_design_rows = !tool.gives_design_rows();
        let tool = tool.resolve(self.parameters()).map_err(invalid)?;
        // Rows for the design's own materials (mitcad#7215).
        if let Some(row) = tool
            .design_cutting_data
            .iter()
            .find(|row| self.material(&row.material).is_none())
        {
            return Err(invalid(format!("there is no material {}", row.material)));
        }
        let mut cam = self.state().cam.clone();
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
            if keep_design_rows {
                tool.design_cutting_data = previous.design_cutting_data.clone();
            }
        }
        tools.put(tool.clone());
        // A holder of the user's own it names: the design keeps a copy
        // (TL6b).
        if let Some(holder) = tool.holder.as_deref() {
            let project = self.cam_project(None);
            part_holders::bring_cam_holder(&mut cam, holder, project.as_deref());
        }
        self.commit_cam(cam, "Set CAM Tool", tool)
    }

    fn delete_cam_tool(&mut self, machine: &str, number: u32) -> Result<(), ModelError> {
        let index = self.cam_machine_index(machine)?;
        let mut cam = self.state().cam.clone();
        if !cam.machines[index].tools.remove(number) {
            return Err(invalid(format!("The machine has no tool {number}.")));
        }
        self.commit_cam(cam, "Delete CAM Tool", ())
    }

    fn generate_cam(&mut self, setup: Option<&SetupRef>) -> Result<Value, ModelError> {
        self.generate_cam_operations(setup, None)
    }

    fn generate_cam_operations(
        &mut self,
        setup: Option<&SetupRef>,
        operations: Option<&[u32]>,
    ) -> Result<Value, ModelError> {
        let indices: Vec<usize> = match (setup, operations) {
            (Some(setup), _) => vec![self.cam_setup_index(setup)?],
            // Some operations without their setup: the setup they are in.
            (None, Some(ids)) => {
                let found = ids.first().and_then(|id| {
                    self.state()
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
            (None, None) => (0..self.state().cam.setups.len()).collect(),
        };
        // The operations up to the last one asked, in the setup's order.
        let only: Option<Vec<u32>> = match operations {
            None => None,
            Some(ids) => {
                let [index] = indices[..] else {
                    return Err(invalid("Name the operations to generate."));
                };
                let st = &self.state().cam.setups[index];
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
        let mut cam = self.state().cam.clone();
        let mut setups = Vec::new();
        let failures = self.side_cache::<CamFailures>();
        for index in indices {
            if self.cam_on_lathe(&self.state().cam.setups[index]) {
                setups.push(self.generate_turning(index, &mut cam)?);
                continue;
            }
            let run = self.compute_cam_setup(index, only.as_deref())?;
            let rapid = run.machine.map_or(5000.0, |m| m.machine.rapid_feed);
            // The machine time: corners, arcs and acceleration.
            let motion = run
                .machine
                .map_or(engine::toolpath::Motion::at_rapid(rapid), |m| {
                    m.machine.motion()
                });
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
                            // What it finds since the design's threads are
                            // read is told once (mitcad#7221).
                            target.threads_told = target.kind.selects_by_thread();
                        }
                        entry["state"] = json!("up_to_date");
                        if !milled.notes.is_empty() {
                            entry["notes"] = json!(milled.notes);
                        }
                        entry["cut_length"] = json!(op.toolpath.cut_length());
                        entry["duration"] = json!(op.toolpath.machine_duration(motion));
                        entry["moves"] = json!(op.toolpath.moves.len());
                    }
                    Some(Err(e)) => {
                        entry["state"] = json!("failed");
                        entry["error"] = json!(e);
                    }
                }
                operations.push(entry);
            }
            let setup_ref = &self.state().cam.setups[index];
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
            let findings = self.cam_with_not_roughed(findings, setup_ref, &run);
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
            // Drills larger than their holes, as Post Process warns of them
            // (mitcad#7220): the operations asked are generated as they are.
            let warnings: Vec<String> = setup_ref
                .operations
                .iter()
                .filter(|o| run.operations.iter().any(|c| c.id == o.id))
                .filter_map(|o| self.cam_drill_oversize(setup_ref, o))
                .collect();
            if !warnings.is_empty() {
                value["warnings"] = json!(warnings);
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

    fn cam_holds_version(&self, body: BodyUid) -> bool {
        self.state().cam.setups.iter().any(|setup| {
            let mut computed = setup
                .operations
                .iter()
                .filter(|op| op.generated.is_some() && !op.suppressed)
                .peekable();
            if computed.peek().is_none() {
                return false;
            }
            let machine = setup
                .machine
                .as_deref()
                .and_then(|m| self.state().cam.machine(m));
            let frame = self.cam_setup_frame(setup);
            let without = |uid| (uid != body).then(|| self.body_version(uid)).flatten();
            let version = |uid| self.body_version(uid);
            let (mut known, mut known_without) = (Prints::default(), Prints::default());
            computed.any(|op| {
                let now =
                    self.cam_fingerprint_known(setup, &frame, machine, op, &version, &mut known);
                self.cam_state(setup, &frame, machine, op, now) == "up_to_date"
                    && now
                        != self.cam_fingerprint_known(
                            setup,
                            &frame,
                            machine,
                            op,
                            &without,
                            &mut known_without,
                        )
            })
        })
    }

    fn cam_setups_json(&self) -> Value {
        let setups: Vec<Value> = (0..self.state().cam.setups.len())
            .map(|i| self.cam_setup_json(i))
            .collect();
        let machines: Vec<Value> = self
            .state()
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

    fn cam_operations_json(&self, setup: &SetupRef) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let value = self.cam_setup_json(index);
        Ok(json!({"setup": value["id"], "operations": value["operations"]}))
    }

    fn cam_toolpaths_json(
        &self,
        setup: &SetupRef,
        operations: Option<&[u32]>,
        moves: bool,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        if self.cam_on_lathe(&self.state().cam.setups[index]) {
            return self.turning_toolpaths_json(index, operations, moves);
        }
        let setup = &self.state().cam.setups[index];
        let run = self.compute_cam_setup(index, operations)?;
        let rapid = run.machine.map_or(5000.0, |m| m.machine.rapid_feed);
        let motion = run
            .machine
            .map_or(engine::toolpath::Motion::at_rapid(rapid), |m| {
                m.machine.motion()
            });
        let ops: Vec<Value> = run
            .operations
            .iter()
            .map(|computed| {
                let op = setup.operation(computed.id);
                let mut value = json!({
                    "id": computed.id,
                    "name": computed.name,
                    "state": op.map_or("not_generated", |op| {
                        self.cam_state(setup, &run.frame, run.machine, op, computed.fingerprint)
                    }),
                });
                match &computed.result {
                    None => {}
                    Some(Ok(milled)) => {
                        let op = &milled.program;
                        if let Some(bottom) = milled.bottom {
                            bottom.write_json(&mut value);
                        }
                        value["toolpath"] = toolpath_json(&op.toolpath, moves);
                        // The stick-out with it: Simulate draws the
                        // spindle's nose that far up (mitcad#3629).
                        value["tool"] = json!({"number": op.tool.number, "name": op.tool.name,
                                               "diameter": op.tool.diameter,
                                               "length": op.tool.length});
                        value["spindle_rpm"] = json!(op.spindle_rpm);
                        value["work_offset"] = json!(setup.work_offset);
                        value["cut_length"] = json!(op.toolpath.cut_length());
                        value["duration"] = json!(op.toolpath.machine_duration(motion));
                        value["bounds"] = json!(op.toolpath.bounds());
                    }
                    Some(Err(e)) => value["error"] = json!(e),
                }
                value
            })
            .collect();
        let mut value = json!({
            "setup": setup.id,
            "work": Self::cam_frame_json(&run.frame),
            "operations": ops,
            "spatial_checks_skipped": run.machine.is_some() && setup.placement.is_none(),
        });
        if moves {
            // On the operations that computed, as Generate's (mitcad#5405).
            let (checked, partial) = self.cam_checks_program(setup, &run);
            value["findings"] = match checked {
                Some((program, places)) => {
                    let mut findings = Self::cam_findings(setup, &run, &program);
                    Self::cam_findings_of_copies(&mut findings, &places, &run);
                    findings
                }
                None => json!([]),
            };
            if partial {
                value["checks_partial"] = json!(true);
            }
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

    fn cam_post_json(
        &self,
        setup: &SetupRef,
        dialect: Option<&str>,
        units: Option<engine::Units>,
        operations: Option<&[u32]>,
        copies: Option<&[u32]>,
        gate: &crate::cam::simulate::PostGate,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let selection = PostSelection::of(
            &self.state().cam.setups[index],
            operations,
            gate.after.as_deref(),
        )?;
        if self.cam_on_lathe(&self.state().cam.setups[index]) {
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
                self.state().cam.setups[index]
                    .with_only_copies(copies, |pattern| {
                        self.cam_pattern_count(&self.state().cam.setups[index], pattern)
                    })
                    .map_err(invalid)?,
            ),
            None => None,
        };
        let setup = placed.as_ref().unwrap_or(&self.state().cam.setups[index]);
        let only = selection.as_ref().map(|s| s.ids.as_slice());
        let run = self.compute_cam_setup(index, only)?;
        let machine = run.machine.ok_or_else(|| invalid(NO_MACHINE))?;
        let own_dialect = tool_changes::dialect_of(setup, machine);
        let id = dialect.map_or_else(|| own_dialect.clone(), str::to_owned);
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
        let (mut program, places) = self.cam_program_placed(setup, &run).map_err(invalid)?;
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
        // A post that ends above the work zero (mitcad#8002): its way back
        // checked before the gate, which does not know the move.
        let ends_at_work_zero = match (&mine, &builtin) {
            (Some((post, _)), _) => post.milling.as_ref().is_some_and(|m| m.work_zero_end),
            (None, Some(post)) => post.ends_at_work_zero(),
            (None, None) => false,
        };
        let return_not_checked = if ends_at_work_zero {
            let sf = run.frame.as_ref().map_err(|e| invalid(e.clone()))?;
            self.cam_work_zero_return(setup, machine, sf, &program)
                .map_err(invalid)?
        } else {
            None
        };
        let mut settings = Self::cam_post_settings(setup);
        let own_units = settings.units;
        if let Some(units) = units {
            settings.units = units;
        }
        // The post gate (H8), when asked (Post Process asks): held while
        // Simulate finds problems, unless written anyway with them listed
        // at its start. A rack changer's moves are read from the program
        // as it is posted here, which Simulate posts as the setup is.
        let post_gate::GateChecks {
            problems: checks,
            said,
        } = if gate.check || gate.write_anyway {
            let posted = tool_changes::PostedAs {
                program: &program,
                places: &places,
                dialect: &id,
                settings: &settings,
            };
            let other = copies.is_some() || id != own_dialect || settings.units != own_units;
            self.cam_post_checks(
                &SetupRef::Id(setup.id),
                only,
                gate,
                other.then_some((&run, &posted)),
            )?
        } else {
            post_gate::GateChecks::default()
        };
        if !checks.is_empty() && !gate.write_anyway {
            return Ok(post_gate::blocked_json(checks, &said));
        }
        program.failed_checks = post_gate::failed_checks(&checks);
        // The fingerprint the record keeps, and the program's code (SS1d)
        // from it without the failed checks; a post of the user's own by
        // the dialect it was copied from, so that a copy posts as it.
        let program_fingerprint = my_post::fingerprint("mitcad-cam-posted-program", &program);
        let code = my_post::program_code(
            &Self::cam_program_fingerprint_for_code(&program),
            mine.as_ref().map_or(id.as_str(), |(p, _)| p.base.as_str()),
            settings.units,
        );
        program.code = Some(code.clone());
        let (text, extension, label) = match (&mine, &builtin) {
            (Some((post, _)), _) => {
                let template = post
                    .milling
                    .as_ref()
                    .ok_or_else(|| invalid("This post of your own is no milling post."))?;
                // A pattern's work offset per copy (PT1) is the built-in
                // posts' and that of a copy that holds it.
                if !template.work_offset_per_copy
                    && program.operations.iter().any(|o| o.copy.is_some())
                {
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
            program: program_fingerprint,
            code: Some(code),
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
        let mut warnings: Vec<String> = setup
            .operations
            .iter()
            .filter(|o| only.is_none_or(|ids| ids.contains(&o.id)))
            .flat_map(|o| {
                // (A thread that is not the model's, mitcad#7221.)
                let thread = self.cam_thread_notice(setup, o).and_then(|notice| {
                    Some(format!("{}: {}", o.name, notice["message"].as_str()?))
                });
                self.cam_drill_oversize(setup, o).into_iter().chain(thread)
            })
            .collect();
        // And stock that stands in a Slope Finishing's way.
        let stands = self.cam_not_roughed(setup, &run).into_iter();
        warnings.extend(stands.map(|(_, message, _)| message));
        warnings.extend(return_not_checked);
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
        // Whether a rack changer's moves were checked (mitcad#6620).
        tool_changes::say(&said, &mut value);
        Ok(value)
    }

    fn cam_machines_json(&self) -> Value {
        let machines: Vec<Value> = self
            .state()
            .cam
            .machines
            .iter()
            .map(|m| {
                let mut value = serde_json::to_value(m).unwrap_or_else(|_| json!({}));
                let used: Vec<u32> = self
                    .state()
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
    fn cam_library_json(&self, project: Option<&Path>) -> Value {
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
                    .state()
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
                    "revision": crate::cam::places::revision(&m.path),
                    "in_design": in_design,
                }));
            }
        }
        // MitCad's example machines (mitcad#2901), after the libraries'.
        for (version, m) in library::example_machines() {
            let in_design = self
                .state()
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

    fn copy_cam_example_machine(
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

    fn cam_example_machine_json(&self, id: &str) -> Result<Value, ModelError> {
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

    fn copy_cam_machine_from_library(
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
        let project = self.cam_project(project);
        let mut cam = self.state().cam.clone();
        if let Some(machine) = cam.machine(&kept).cloned() {
            for tool in &machine.tools.tools {
                if let Some(holder) = tool.holder.as_deref() {
                    part_holders::bring_cam_holder(&mut cam, holder, project.as_deref());
                }
            }
        }
        if cam.holders != self.state().cam.holders {
            self.commit_cam(cam, "Set CAM Holders", ())?;
        }
        Ok(kept)
    }

    fn save_cam_machine_to_library(
        &mut self,
        machine: &str,
        library_kind: CamLibrary,
        project: Option<&Path>,
        as_id: Option<&str>,
    ) -> Result<(PathBuf, u32), ModelError> {
        let index = self.cam_machine_index(machine)?;
        let folder = library::library_folder(library_kind, project).map_err(invalid)?;
        let id = as_id.unwrap_or(machine).to_owned();
        let saved = self.state().cam.machines[index].clone();
        let (path, version) = library::write_machine(&folder, &id, &saved).map_err(invalid)?;
        let mut cam = self.state().cam.clone();
        cam.machines[index].origin = Some(MachineOrigin {
            library: library_kind.id().to_owned(),
            id,
            version,
        });
        self.commit_cam(cam, "Save CAM Machine", (path, version))
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamOps<K: Kernel> {
    /// Commits a changed CAM state as one undo step that recomputes
    /// nothing; none when nothing changed.
    fn commit_cam<T>(&mut self, cam: CamState, label: &str, value: T) -> Result<T, ModelError>;

    /// A program's fingerprint for its code (SS1d): without the post
    /// gate's failed checks and the code itself.
    fn cam_program_fingerprint_for_code(program: &engine::Program) -> String;

    fn cam_value(&self, value: &Option<CamValue>, kind: ValueKind) -> Result<Option<f64>, String>;

    /// The engine's adaptive settings (its `Adaptive`) from an operation's.
    fn cam_adaptive_json(
        &self,
        settings: &AdaptiveSettings,
        tool: &crate::cam::CamTool,
        machine: &engine::Machine,
        feed: f64,
    ) -> Result<serde_json::Value, String>;

    /// From the coordinates of a reference's component to the design's
    /// (see [`Self::cam_path`]).
    fn cam_placement(
        &self,
        owner: Option<ComponentUid>,
        occurrence: &OccurrencePath,
    ) -> Result<Transform, String>;

    /// Where an operation's input is placed; the stock is in the design's
    /// coordinates.
    fn cam_input_placement(&self, input: &CamInput) -> Result<Transform, String>;

    /// A body of a setup with its placement.
    fn cam_body_placed(&self, body: &CamBody) -> Result<(BodyUid, Transform), String>;

    /// A point reference, or an axis's point (a hole's cylindrical face),
    /// in the design, placed by the occurrence it was picked in.
    fn cam_point(&self, at: &GeomRef, occurrence: &OccurrencePath) -> Result<[f64; 3], String>;

    /// A flat face's or a plane's origin in the design, placed by the
    /// occurrence it was picked in (a lathe's work zero, mitcad#2761);
    /// none when the reference is not planar, the placement's problem
    /// when it cannot be placed.
    fn cam_plane_origin(
        &self,
        at: &GeomRef,
        occurrence: &OccurrencePath,
    ) -> Option<Result<[f64; 3], String>>;

    /// A direction of the work coordinates in the design: a plane's
    /// normal and X (`None` for an axis), else an axis's direction, as
    /// the occurrence places them; none when it is not found.
    fn cam_direction(
        &self,
        reference: &GeomRef,
        occurrence: &OccurrencePath,
        plane_first: bool,
    ) -> Option<([f64; 3], Option<[f64; 3]>)>;

    /// The bodies a setup machines, each with its placement: its own,
    /// else every body as placed in the design but the stock body and a
    /// wing that is only its structure's reference (mitcad#7196).
    fn cam_setup_bodies(&self, setup: &CamSetup) -> Result<Vec<(BodyUid, Transform)>, String>;

    /// [`Document::cam_setup_bodies`] with the occurrence each is placed
    /// by (H1a: a hole's input in that placement); a nest's copies have
    /// none.
    fn cam_setup_bodies_at(
        &self,
        setup: &CamSetup,
    ) -> Result<Vec<(BodyUid, Transform, OccurrencePath)>, String>;

    /// The placed bodies' bounding boxes in the axes of `axes` (its origin
    /// the model's).
    fn cam_box(
        &self,
        bodies: &[(BodyUid, Transform)],
        axes: &WorkFrame,
    ) -> Option<([f64; 3], [f64; 3])>;

    /// A setup's work coordinates and stock at the marker.
    fn cam_setup_frame(&self, setup: &CamSetup) -> Result<SetupFrame, String>;

    /// The segments of the kernel's curves in the work plane, the curves
    /// in their component's coordinates placed by `placement`.
    fn cam_curve_segments(
        curves: &[crate::Curve3],
        placement: &Transform,
        frame: &WorkFrame,
    ) -> Vec<Seg>;

    /// The segments of the edges of `body` an operation picked, in the work
    /// plane.
    fn cam_edge_segments(
        &self,
        body: BodyUid,
        edges: &[crate::topo::EdgeName],
        placement: &Transform,
        frame: &WorkFrame,
    ) -> Result<Vec<outline::Seg>, String>;

    /// An operation's inputs as outlines and points in the work plane.
    fn cam_outlines(&self, op: &CamOperation, sf: &SetupFrame) -> Result<Outlines, String>;

    /// The surfaces a 3-axis operation machines, in the work coordinates:
    /// its bodies' meshes (the setup's bodies when it picked none), each
    /// within [`CAM_SURFACE_DEVIATION`] and placed by its occurrence.
    fn cam_surface(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Surface, String>;

    /// The meshes of [`Self::cam_surface`], one after the other.
    fn cam_surface_mesh(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<TriMesh, String>;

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
    ) -> Result<Map<String, Value>, String>;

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
    ) -> Result<bool, String>;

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
    ) -> Result<MilledOperation, String>;

    /// The operations a rest machining follows as they cut (mitcad#2821,
    /// [`rest_upstream`]), in their order; one in a pattern this one is
    /// not in, at every copy. None for a bigger tool. Refused when one of
    /// them fails: what it leaves is not known.
    fn cam_rest_program(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        done: &[Computed],
    ) -> Result<Option<Program>, String>;

    /// The toolpaths of the operations `upstream` of `op`, in order and at
    /// the copies of their patterns: those of `done`, else those kept, else
    /// computed. Refused in words when one of them fails.
    fn cam_program_upstream(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        upstream: &[&CamOperation],
        done: &[Computed],
    ) -> Result<Program, String>;

    /// The stock as the operations a rest machining follows cut it
    /// ([`Self::cam_rest_program`]): the setup's stock on a grid an eighth
    /// of the smallest tool's diameter apart (this one's too, at most
    /// [`MAX_NODES`] nodes), their toolpaths cut into it in order by the
    /// stock simulation.
    fn cam_rest_stock(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        diameter: f64,
        done: &[Computed],
    ) -> Result<Option<HeightMap>, String>;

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
    ) -> Result<(Outlines, bool), String>;

    /// A 2D Chamfer's Chamfer Width, Chamfer Tip Offset and Chamfer
    /// Clearance, the left out ones by default: 0.5 mm wide, the tip 0.5 mm
    /// below a sharp tip's chamfer (0 below a flat tip's), no clearance.
    fn cam_chamfer_values(
        &self,
        op: &CamOperation,
        tool: &engine::tool::Tool,
    ) -> Result<(f64, f64, f64), String>;

    /// How a Helical Bore goes down (mitcad#6014): the most a turn (mm)
    /// and the steepest (degrees). Its Pitch and Ramping Angle, each a
    /// limit of its own; without a Pitch at most the default step down a
    /// turn, and without either [`BORE_ANGLE`].
    fn cam_bore_descent(
        &self,
        op: &CamOperation,
        tool: &crate::cam::CamTool,
    ) -> Result<(f64, Option<f64>), String>;

    /// The Ramp Feedrate of `op` cutting at `feed` (RF1): its own, else a
    /// share of the feed, no faster down than `plunge`
    /// ([`Self::cam_ramp_share`]); none for an operation from before it
    /// (its ramps and helixes at the plunge feed).
    fn cam_ramp_feed(
        &self,
        op: &CamOperation,
        feed: f64,
        plunge: f64,
    ) -> Result<Option<f64>, String>;

    /// An empty Ramp Feedrate's value: [`crate::cam::RAMP_SHARE`] of
    /// `feed`, but on a steep ramp or helix (its angle, degrees from the
    /// horizontal) only as much as takes the tool down no faster than
    /// `plunge`; whether that limits it. A typed value is not limited.
    fn cam_ramp_share(&self, op: &CamOperation, feed: f64, plunge: f64) -> (f64, bool);

    /// An operation's top, clearance and retract heights ([`OpLevels`]).
    fn cam_op_levels(&self, op: &CamOperation, sf: &SetupFrame) -> Result<OpLevels, String>;

    /// How far over the hole a rigid tapping starts at least (mm): none for
    /// any other operation.
    fn cam_tap_room(op: &CamOperation, tool: &CamTool) -> Option<f64>;

    /// [`Self::cam_op_levels`] with `tool`: a rigid tapping's own Retract
    /// Height as far up as it needs to get in step.
    fn cam_op_levels_with(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        tool: Option<&CamTool>,
    ) -> Result<OpLevels, String>;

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
    ) -> Result<MilledOperation, String>;

    /// [`Self::cam_compute_with`] without the Clamp Height: the moves of one
    /// operation with its own tool, values and picks, and its notes. A value
    /// left empty is worked out here, by the same functions the panel's Auto
    /// values and the fingerprint ask. Rest Machining, V-Carve Clearances, and
    /// a Texture that skips strokes in air go by the stock that the operations
    /// in `done` left. Refused in words, with the place where there is one;
    /// never a path in part.
    fn cam_compute_raw(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        outlines: Option<Outlines>,
        done: &[Computed],
    ) -> Result<MilledOperation, String>;

    /// An operation's fingerprint (see the module documentation).
    fn cam_fingerprint(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        machine: Option<&CamMachine>,
        op: &CamOperation,
    ) -> u128;

    /// An operation's state at its `fingerprint` ([`state`]); one generated
    /// when fingerprints had the setup's patterns whole (mitcad#7227) is up
    /// to date while that fingerprint holds.
    fn cam_state(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        fingerprint: u128,
    ) -> &'static str;

    /// [`Self::cam_fingerprint`] with those of the setup's operations worked
    /// out so far, by id: an operation that follows the ones before it (a
    /// drilling with Auto Top, a rest machining) takes theirs from there.
    /// Without that each such operation would work out all before it again,
    /// twice the work for every one more.
    fn cam_fingerprint_known(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        version: &dyn Fn(BodyUid) -> Option<u128>,
        known: &mut Prints,
    ) -> u128;

    /// The work of [`Self::cam_fingerprint_known`].
    fn cam_fingerprint_afresh(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        version: &dyn Fn(BodyUid) -> Option<u128>,
        known: &mut Prints,
    ) -> u128;

    /// Computes a setup's operations (all, or those of `only`). Fails only
    /// when canceled; what was computed before that is kept.
    fn compute_cam_setup(
        &self,
        index: usize,
        only: Option<&[u32]>,
    ) -> Result<SetupRun<'_>, ModelError>;

    fn cam_setup_run(&self, index: usize, only: Option<&[u32]>) -> SetupRun<'_>;

    /// The machine check's findings of a computed program. Only the
    /// travel and keep-out checks need the work zero's machine position.
    fn cam_findings(setup: &CamSetup, run: &SetupRun<'_>, program: &Program) -> Value;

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
    );

    /// The post settings of a setup, with its probing option.
    fn cam_post_settings(setup: &CamSetup) -> engine::PostSettings;

    /// A setup's work frame as JSON (model coordinates), or its error.
    fn cam_frame_json(frame: &Result<SetupFrame, String>) -> Value;

    /// What is wrong with a setup in this design: its machine, bodies,
    /// references and values.
    fn check_cam_setup(&self, cam: &CamState, setup: &CamSetup) -> Result<(), ModelError>;

    /// What is wrong with an operation in its setup: its tool, inputs and
    /// values.
    fn check_cam_operation(
        &self,
        cam: &CamState,
        setup: &CamSetup,
        op: &CamOperation,
    ) -> Result<(), ModelError>;

    /// A new setup's defaults (`cam_setup_add` before its fields): the
    /// design's only machine, if it has one.
    fn new_cam_setup(cam: &CamState, id: u32) -> CamSetup;

    /// A setup command's fields with its Stock Material checked and a
    /// cutting group's word as the material it means (mitcad#7215).
    fn with_stock_choice(&self, input: CamSetupInput) -> Result<CamSetupInput, ModelError>;

    /// The speeds and the step down an operation takes where it types none,
    /// as far as they differ from the tool's own for its setup's word of
    /// before (`CamSetup::cut_as`): what puts the toolpath out of date when
    /// the stock's material or the calculator's answer changes. None while
    /// they are the same.
    fn cam_speeds_changed(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        tool: Option<&CamTool>,
    ) -> Option<Vec<Option<f64>>>;

    /// A new operation of `kind` cutting with `tool` in `setup`, its values
    /// empty: a contour or drilling on a mill resolves an empty Bottom from
    /// its picks (mitcad#2702; `cam_operation_add` before its fields are set,
    /// and the new operations `cam_auto_bottom` and `cam_operation_auto` ask of).
    fn new_cam_operation(
        &self,
        setup: &CamSetup,
        id: u32,
        name: String,
        kind: OperationKind,
        tool: u32,
    ) -> CamOperation;

    /// The setup and index of an operation.
    fn cam_operation_index(&self, operation: u32) -> Result<(usize, usize), ModelError>;

    /// Keeps a machine in `cam`, in place of the one of its id.
    fn keep_cam_machine(&self, cam: &mut CamState, machine: CamMachine) -> Result<(), ModelError>;

    fn cam_machine_index(&self, id: &str) -> Result<usize, ModelError>;

    /// An operation as JSON with its `state` ([`Self::cam_state`]): `failed` with its `error` while
    /// the last Generate's failure still holds for its inputs
    /// (mitcad#2841, [`CamFailures`]), unless it is up to date or
    /// suppressed.
    fn cam_operation_json(
        &self,
        op: &CamOperation,
        fingerprint: u128,
        state: &'static str,
    ) -> Value;

    /// A setup as JSON: its definition, its work frame (`work`, model
    /// coordinates, or its `error`) and its operations with their states.
    fn cam_setup_json(&self, index: usize) -> Value;
}

impl<K: Kernel> CamOps<K> for Document<K> {
    fn commit_cam<T>(&mut self, cam: CamState, label: &str, value: T) -> Result<T, ModelError> {
        if cam == self.state().cam {
            return Ok(value);
        }
        let label = label.to_owned();
        self.apply_with(move |state| {
            state.comments_follow_patterns(&cam);
            state.cam = cam;
            Ok((label, value, false))
        })
    }

    // Values and references.
    fn cam_program_fingerprint_for_code(program: &engine::Program) -> String {
        let mut bare = program.clone();
        bare.failed_checks.clear();
        bare.code = None;
        my_post::fingerprint("mitcad-cam-posted-program", &bare)
    }

    fn cam_value(&self, value: &Option<CamValue>, kind: ValueKind) -> Result<Option<f64>, String> {
        value
            .as_ref()
            .map(|v| v.evaluate(self.parameters(), kind))
            .transpose()
    }

    fn cam_adaptive_json(
        &self,
        settings: &AdaptiveSettings,
        tool: &crate::cam::CamTool,
        machine: &engine::Machine,
        feed: f64,
    ) -> Result<serde_json::Value, String> {
        let AdaptiveSettings {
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
        } = settings;
        let mut adaptive = json!({});
        if let Some(degrees) = self.cam_value(max_engagement, ValueKind::Angle)? {
            adaptive["max_engagement"] = json!(degrees);
        }
        // Optimal Load: the width of a straight
        // cut, so the arc `acos(1 - 2 load / D)`.
        if let Some(load) = self.cam_value(optimal_load, ValueKind::Length)? {
            let cos = 1.0 - 2.0 * load / tool.end_size().0;
            if !(load > 0.0 && cos > -1.0 && cos < 1.0) {
                return Err(OPTIMAL_LOAD.to_owned());
            }
            adaptive["max_engagement"] = json!(cos.acos().to_degrees());
        }
        if let Some(transition) = transition_type {
            adaptive["transition_type"] = json!(transition);
        }
        // Minimum Cutting Radius.
        if let Some(mm) = self.cam_value(min_cutting_radius, ValueKind::Length)? {
            adaptive["min_cutting_radius"] = json!(mm);
        }
        // No-Engagement Feedrate; empty: the machine's
        // maximum feed (old designs too), never
        // slower than the cutting feed.
        let quiet = self
            .cam_value(no_engagement_feed, ValueKind::Length)?
            .unwrap_or(machine.max_feed.max(feed));
        adaptive["no_engagement_feed"] = json!(quiet);
        // The machine its plans are timed for, on
        // machine time.
        // The Z acceleration is for the times shown: it moves no path.
        adaptive["motion"] = json!(engine::toolpath::Motion {
            accel_z: None,
            ..machine.motion()
        });
        // Lift Height.
        if let Some(mm) = self.cam_value(lift_height, ValueKind::Length)? {
            adaptive["lift_height"] = json!(mm);
        }
        // Direction "Both Ways".
        if *both_ways {
            adaptive["both_ways"] = json!(true);
        }
        // Minimum Ramp Diameter.
        if let Some(mm) = self.cam_value(min_ramp_diameter, ValueKind::Length)? {
            adaptive["min_ramp_diameter"] = json!(mm);
        }
        // Maximum Ramp Stepdown and Ramp
        // Clearance Height.
        if let Some(mm) = self.cam_value(max_ramp_stepdown, ValueKind::Length)? {
            adaptive["max_ramp_stepdown"] = json!(mm);
        }
        if let Some(mm) = self.cam_value(ramp_clearance, ValueKind::Length)? {
            adaptive["ramp_clearance"] = json!(mm);
        }
        Ok(adaptive)
    }

    // Placements: CAM's references are read in their components'
    // coordinates and placed where the occurrence they were picked in
    // places them (see `CamInput`).
    fn cam_placement(
        &self,
        owner: Option<ComponentUid>,
        occurrence: &OccurrencePath,
    ) -> Result<Transform, String> {
        self.cam_path(owner, occurrence)
            .map(|path| self.path_transform(&path))
    }

    fn cam_input_placement(&self, input: &CamInput) -> Result<Transform, String> {
        let Some(occurrence) = input.occurrence() else {
            return Ok(Transform::IDENTITY);
        };
        let owner = match (input, input.source()) {
            (CamInput::Point { at, .. } | CamInput::Text { at, .. }, _) => self.cam_ref_owner(at),
            (_, (Some(body), _)) => self.body_component(body),
            (_, (_, Some(sketch))) => self.feature(sketch).map(|f| f.component),
            _ => None,
        };
        self.cam_placement(owner, occurrence)
    }

    fn cam_body_placed(&self, body: &CamBody) -> Result<(BodyUid, Transform), String> {
        self.cam_placement(self.body_component(body.body), &body.occurrence)
            .map(|placement| (body.body, placement))
    }

    fn cam_point(&self, at: &GeomRef, occurrence: &OccurrencePath) -> Result<[f64; 3], String> {
        let point = match self.resolve_point(at) {
            Ok(point) => point,
            Err(_) => self.cam_axis(at).map(|axis| axis.origin).ok_or_else(|| {
                "A point of the CAM setup or operation cannot be found.".to_owned()
            })?,
        };
        let placement = self.cam_placement(self.cam_ref_owner(at), occurrence)?;
        Ok(placement.apply_point(point))
    }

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
        let axis = self.cam_axis(reference)?;
        Some((placement.apply_vector(axis.direction), None))
    }

    fn cam_setup_bodies(&self, setup: &CamSetup) -> Result<Vec<(BodyUid, Transform)>, String> {
        Ok(self
            .cam_setup_bodies_at(setup)?
            .into_iter()
            .map(|(body, placement, _)| (body, placement))
            .collect())
    }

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
        // Nor is a wing that is only its structure's reference
        // (mitcad#7196).
        Ok(self
            .instances()
            .into_iter()
            .filter(|i| !self.is_reference_body(i.body))
            .filter(|i| {
                !left_out
                    .iter()
                    .any(|(body, path)| i.body == *body && i.path == *path)
            })
            .map(|i| (i.body, i.transform, OccurrencePath(i.path)))
            .collect())
    }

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
        let bodies = self.cam_setup_bodies(setup)?;
        let parts = self.cam_box(&bodies, &axes);
        // The top of the outlines that stand for the bodies when there are
        // none (mitcad#8005).
        let mut picks_top = None;
        let mut bar = None;
        // A nest's sheet (mitcad#3362): its stock's box as thick as the job.
        let nest = self.cam_nest_sheet(setup)?;
        let sheet_box = nest.map(|at| self.cam_nest_stock_box(at, &axes));
        let (min, max) = match &setup.stock {
            _ if sheet_box.is_some() => sheet_box.unwrap_or_default(),
            Stock::AroundBodies { side, top, bottom } => {
                let (lo, hi) = parts.ok_or_else(|| sketch_stock::no_bodies(on_lathe))?;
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
            // Without bodies a mill's stands by the sketch outlines its
            // operations pick (mitcad#8005), which may reach past it.
            Stock::Fixed {
                x,
                y,
                z,
                top,
                x_offset,
                y_offset,
            } => {
                let (lo, hi) = match parts {
                    Some(found) => found,
                    None if bodies.is_empty() && !on_lathe => {
                        let found = self.cam_picks_box(setup, &axes);
                        picks_top = Some(found.1[2]);
                        found
                    }
                    None => return Err(sketch_stock::NO_SHAPES.to_owned()),
                };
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
                    return Err(TOP_OFFSET_BELOW.to_owned());
                }
                // What the bodies need: their size, and on Z the offset too.
                let need = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2] + top];
                let short: Vec<String> = ["X", "Y", "Z"]
                    .iter()
                    .zip(need.iter().zip(size.iter()))
                    .filter(|(_, (need, size))| **size + 1e-6 < **need)
                    .map(|(axis, (need, _))| format!("{axis} {}", (need * 1000.0).ceil() / 1000.0))
                    .collect();
                if parts.is_some() && !short.is_empty() {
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
                if parts.is_some() && !out.is_empty() {
                    return Err(format!(
                        "The stock's offset leaves the bodies sticking out of it: {}. Make the offset smaller.",
                        out.join(", ")
                    ));
                }
                (min, max)
            }
            // A round bar (GitHub #2061): the bodies in its middle, its top
            // `top` over them; without bodies as a bought size.
            Stock::Round {
                diameter,
                length,
                axis,
                top,
            } if !on_lathe => {
                let sizes = round_stock::RoundSizes {
                    diameter: diameter.evaluate(params, ValueKind::Length)?,
                    length: length.evaluate(params, ValueKind::Length)?,
                    axis: *axis,
                    top: top.evaluate(params, ValueKind::Length)?,
                };
                let stands = match parts {
                    Some(found) => found,
                    None if bodies.is_empty() => {
                        let found = self.cam_picks_box(setup, &axes);
                        picks_top = Some(found.1[2]);
                        found
                    }
                    None => return Err(sketch_stock::NO_SHAPES.to_owned()),
                };
                bar = Some(*axis);
                self.cam_round_box(&sizes, stands, &bodies, &axes)?
            }
            Stock::Round { .. } => return Err(turning::ROUND_ON_LATHE.to_owned()),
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
        let bodies_top = parts
            .map(|(_, hi)| hi[2])
            .or(picks_top)
            .map_or(stock_max[2], |top| top - origin[2]);
        let model_box = parts.map(|(lo, hi)| (sub(lo, origin), sub(hi, origin)));
        let safe_z = stock_max[2] + setup.safe_height.evaluate(params, ValueKind::Length)?;
        let clamp_z = match &setup.clamp_height {
            Some(v) if !on_lathe => {
                let z = v.evaluate(params, ValueKind::Length)?;
                if !z.is_finite() {
                    return Err("The Clamp Height is not a number.".to_owned());
                }
                Some(z)
            }
            _ => None,
        };
        Ok(SetupFrame {
            frame,
            stock_min,
            stock_max,
            bar,
            bodies_top,
            model_box,
            safe_z: clamp_z.map_or(safe_z, |c| safe_z.max(c)),
            clamp_z,
            nest,
        })
    }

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

    fn cam_edge_segments(
        &self,
        body: BodyUid,
        edges: &[crate::topo::EdgeName],
        placement: &Transform,
        frame: &WorkFrame,
    ) -> Result<Vec<outline::Seg>, String> {
        let shape = self.body_shape(body).ok_or_else(|| GONE_BODY.to_owned())?;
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
        Ok(Self::cam_curve_segments(&curves, placement, frame))
    }

    fn cam_outlines(&self, op: &CamOperation, sf: &SetupFrame) -> Result<Outlines, String> {
        // A Trace's are lines, open or closed, not areas.
        // So are a Texture's along picked curves.
        if matches!(
            op.kind,
            OperationKind::Trace { .. }
                | OperationKind::Texture {
                    picked_curves: true,
                    ..
                }
        ) {
            return self.cam_trace_outlines(op, sf);
        }
        // A Deburr's are edges of any height, found on the bodies.
        if matches!(op.kind, OperationKind::Deburr { .. }) {
            return Ok(Outlines::default());
        }
        let mut out = Outlines::default();
        // A 3-axis operation's Boundary faces as the area they cover seen
        // from above (mitcad#5415), when one is not planar and level.
        let seen_from_above = self.cam_faces_seen_from_above(op, sf)?;
        let mut covered: Vec<covered_faces::WorkTriangle> = Vec::new();
        let mut face_meshes = covered_faces::FaceMeshCache::new();
        let mut around: Vec<Seg> = Vec::new();
        // A Texture's rows fill what its picked edges and curves enclose:
        // one inside another is an island.
        let textured = matches!(op.kind, OperationKind::Texture { .. });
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
                        out.add_loops(vec![c], sf.stock_max[2], AreaSource::Other);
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
                        out.add_loops(loops, z, AreaSource::Face);
                    }
                    CamInput::Region { sketch, region, .. } => {
                        let gone = || "A sketch profile of the operation is gone.".to_owned();
                        // A whole text (mitcad#4339, mitcad#5828): every
                        // letter it has now, so that an edit of its words,
                        // font or height carries over; else the one region.
                        // Its letters left to right, each named by its
                        // character and the text's height (mitcad#5836).
                        let (frame, profiles) = if let Some(text) = region.text() {
                            self.cam_text_has_areas(*sketch, text)?;
                            let (frame, pieces, _) =
                                self.profile_pieces(*sketch, region).ok_or_else(gone)?;
                            (frame, self.cam_text_letters(*sketch, text, pieces))
                        } else {
                            let (frame, profile) =
                                self.profile_region(*sketch, region).ok_or_else(gone)?;
                            (frame, vec![(profile, None)])
                        };
                        for (profile, letter) in profiles {
                            let (loops, z) = Self::cam_profile_loops(
                                profile,
                                &frame,
                                &placement,
                                sf,
                                "A sketch profile of the operation is not level with the work plane.",
                            )?;
                            out.add_letter_loops(loops, z, letter);
                        }
                    }
                    // Every closed area of a sketch (mitcad#5836).
                    CamInput::Sketch { sketch, .. } => {
                        for (loops, z, letter) in self.cam_sketch_areas(*sketch, &placement, sf)? {
                            out.add_letter_loops(loops, z, letter);
                        }
                    }
                    // A typed text (mitcad#5836), its letters left to right.
                    CamInput::Text {
                        text,
                        at,
                        occurrence,
                        ..
                    } => {
                        for (loops, z, letter) in self
                            .cam_typed_text_letters(text, at, occurrence, &placement, &moved, sf)?
                        {
                            out.add_letter_loops(loops, z, letter);
                        }
                    }
                    // Round a 3-axis operation's Boundary, at any height:
                    // joined over all the inputs below.
                    CamInput::Edges { body, edges, .. } if op.kind.machines_surfaces() => {
                        around.extend(self.cam_edge_segments(*body, edges, &placement, &sf.frame)?);
                    }
                    CamInput::Edges { body, edges, .. } => {
                        let segs = self.cam_edge_segments(*body, edges, &placement, &sf.frame)?;
                        if textured {
                            let (areas, open): (Vec<Chain>, Vec<Chain>) = outline::chains(segs)
                                .into_iter()
                                .partition(|chain| chain.contour.closed);
                            if !open.is_empty() {
                                out.leave_out(texture::TEXTURE_OPEN_LEFT_OUT);
                            }
                            if !areas.is_empty() {
                                let (loops, z) = level_loops(
                                    areas,
                                    "Edges of the operation are not level with the work plane.",
                                )?;
                                out.add_loops(loops, z, AreaSource::Edges);
                            }
                            continue;
                        }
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
                            out.add_chain(chain, AreaSource::Edges);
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
                        // A V-Carve's as well (mitcad#5917).
                        let inlay = matches!(op.kind, OperationKind::Inlay { .. });
                        let vcarve =
                            inlay || textured || matches!(op.kind, OperationKind::VCarve { .. });
                        let checked = match op.kind {
                            OperationKind::Pocket | OperationKind::Adaptive { .. } => true,
                            OperationKind::Contour { side, .. } => side != Side::On,
                            _ => vcarve,
                        };
                        let left = if checked {
                            // (A Texture's that overlap would be cut twice.)
                            crossing_chains(&chains, vcarve && !textured, &mut out.left_out)
                        } else {
                            BTreeSet::new()
                        };
                        let mut areas: Vec<Chain> = Vec::new();
                        for (i, chain) in chains.into_iter().enumerate() {
                            if left.contains(&i) {
                                continue;
                            }
                            if !vcarve {
                                out.add_chain(chain, AreaSource::Sketch);
                            } else if chain.contour.closed {
                                areas.push(chain);
                            } else {
                                // A V-Carve carves closed areas only: its
                                // open chains are left out in words
                                // (mitcad#5917).
                                out.leave_out(if inlay {
                                    INLAY_OPEN_LEFT_OUT
                                } else if textured {
                                    texture::TEXTURE_OPEN_LEFT_OUT
                                } else {
                                    V_CARVE_OPEN_LEFT_OUT
                                });
                            }
                        }
                        // A V-Carve's outlines nested together, even-odd:
                        // a letter's counter is a hole in it (mitcad#5917).
                        if !areas.is_empty() {
                            let (loops, z) = level_loops(
                                areas,
                                "Sketch curves of the operation are not level with the work plane.",
                            )?;
                            out.add_loops(loops, z, AreaSource::Sketch);
                        }
                    }
                    CamInput::Point { at, occurrence, .. } => {
                        let w = sf
                            .frame
                            .to_work(moved.apply_point(self.cam_point(at, occurrence)?));
                        out.points.push([w[0], w[1]]);
                    }
                    // A body's surfaces, read by the 3-axis operations
                    // (`cam_surface`).
                    CamInput::Body { .. } | CamInput::Avoid { .. } => {}
                }
            }
        }
        if seen_from_above {
            Self::cam_add_covered(&mut out, &covered)?;
        }
        out.add_edges_round(around)?;
        Ok(out)
    }

    fn cam_surface(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<Surface, String> {
        Surface::new(&self.cam_surface_mesh(setup, sf, op)?).map_err(|e| e.message)
    }

    fn cam_surface_mesh(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
    ) -> Result<TriMesh, String> {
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
            bodies = match op.kind {
                OperationKind::Deburr { .. } => self.cam_deburr_bodies(setup)?,
                _ => self.cam_setup_bodies(setup)?,
            };
            if bodies.is_empty() && setup.stock.body().is_some() {
                return Err(ONLY_THE_STOCK.to_owned());
            }
        }
        let tolerance = cam_surface_tolerance();
        let mut mesh = TriMesh::default();
        for (body, placement) in bodies {
            // A mirrored placement turns the triangles over: back, so that
            // they face out of the body.
            let mirrored = placement.determinant() < 0.0;
            let shape = self.body_shape(body).ok_or_else(|| {
                "A body the operation reads is not in the design at the timeline marker.".to_owned()
            })?;
            let part = self
                .kernel()
                .measured_triangle_mesh(shape, &tolerance)
                .map_err(|_| "A body of the operation cannot be meshed.".to_owned())?;
            let base = mesh.vertices.len() as u32;
            mesh.vertices.extend(
                part.vertices
                    .iter()
                    .map(|p| sf.frame.to_work(placement.apply_point(*p))),
            );
            mesh.triangles.extend(part.triangles.iter().map(|t| {
                let [a, b, c] = t.map(|i| i + base);
                if mirrored { [a, c, b] } else { [a, b, c] }
            }));
        }
        Ok(mesh)
    }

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
            // By their spacing along each outline (GitHub #1770), at their
            // positions (mitcad#6197; the caller gives the points, which
            // lie in the setup's work plane), else by their count.
            let layout = match (&tabs.spacing, &tabs.positions) {
                (Some(spacing), _) => json!({"by": "spacing", "spacing": length(spacing)?}),
                (None, Some(_)) => json!({"by": "positions", "points": []}),
                (None, None) => json!({"by": "count", "count": tabs.count.unwrap_or(1)}),
            };
            let mut value = json!({"layout": layout,
                       "width": length(&tabs.width)?, "height": length(&tabs.height)?});
            if !tabs.shape.is_flat() {
                value["shape"] = json!(tabs.shape);
            }
            out.insert("tabs".to_owned(), value);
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
        // Slot Feedrate and Feed Reduction (mitcad#8014); the caller gives
        // the stock.
        if let Some(feed) = &op.slot_feedrate {
            out.insert(
                "slot_feed".to_owned(),
                json!({"feed": length(feed)?, "mode": op.feed_reduction.unwrap_or_default()}),
            );
        }
        if op.repeat_finishing_pass {
            out.insert("repeat_finishing".to_owned(), json!(true));
        }
        if let Some(overlap) = &op.finishing_overlap {
            out.insert("finishing_overlap".to_owned(), json!(length(overlap)?));
        }
        // A Contour's ramp down the contour (mitcad#3017), Waterline
        // Finishing's Ramp (mitcad#6016): the engine's `ramp` `{angle
        // (degrees), max_stepdown, feed}`, left out ones null (the step
        // down, the cutting feed).
        let ramp = match &op.kind {
            OperationKind::Contour { .. } => op.contour_ramp.as_ref(),
            OperationKind::WaterlineFinish { ramp, .. } => ramp.as_ref(),
            _ => None,
        };
        if let Some(ramp) = ramp {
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

    fn cam_rest_program(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        done: &[Computed],
    ) -> Result<Option<Program>, String> {
        let Some(upstream) = rest_upstream(&self.state().cam, setup, op)? else {
            return Ok(None);
        };
        if machine.machine.lathe.is_some() {
            return Err(
                "Rest machining from earlier operations works on a milling machine: on \
                        a lathe, follow a bigger tool."
                    .to_owned(),
            );
        }
        self.cam_program_upstream(setup, sf, machine, op, &upstream, done)
            .map(Some)
    }

    fn cam_program_upstream(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        upstream: &[&CamOperation],
        done: &[Computed],
    ) -> Result<Program, String> {
        let chosen = matches!(op.kind.rest_source(), Some(RestSource::Operation { .. }));
        // Toolpaths kept from before ([`CamComputed`]): an adaptive
        // clearing takes a while to make again.
        let kept = self.side_cache::<CamComputed>();
        let mut program = Program::new(&setup.name, sf.safe_z);
        for &earlier in upstream {
            let computed = done
                .iter()
                .find(|c| c.id == earlier.id)
                .and_then(|c| c.result.clone());
            let result = match computed {
                Some(result) => result,
                None => {
                    let frame = Ok(*sf);
                    let print = self.cam_fingerprint(setup, &frame, Some(machine), earlier);
                    let key = (setup.id, earlier.id, print);
                    match kept.get(key) {
                        Some(milled) => Ok(milled),
                        None => {
                            // (A drilling with the holes it finds.)
                            let made = self.cam_op_with_holes(setup, sf, earlier).and_then(|o| {
                                self.cam_compute_operation(setup, sf, machine, &o, done)
                            });
                            if let Ok(milled) = &made {
                                kept.keep(key, milled);
                            }
                            made
                        }
                    }
                }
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
            let cut = self.cam_cut_before(setup, sf, op, earlier, milled.program)?;
            program.operations.extend(cut);
        }
        Ok(program)
    }

    fn cam_rest_stock(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        diameter: f64,
        done: &[Computed],
    ) -> Result<Option<HeightMap>, String> {
        let Some(program) = self.cam_rest_program(setup, sf, machine, op, done)? else {
            return Ok(None);
        };
        let finest = sim::finest_step(&program).min((diameter / NODES_ACROSS_TOOL).max(MIN_STEP));
        let initial = self.cam_stock_map(setup, sf, finest, MAX_NODES)?;
        Ok(Some(
            sim::simulate(&program, initial, None, |_, _| {}).stock,
        ))
    }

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
            && let Some(chosen) = rest_upstream(&self.state().cam, setup, op)?
                .and_then(|upstream| upstream.first().copied())
        {
            return Ok((self.cam_outlines(chosen, sf)?, true));
        }
        Ok((self.cam_outlines(op, sf)?, false))
    }

    fn cam_chamfer_values(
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

    fn cam_bore_descent(
        &self,
        op: &CamOperation,
        tool: &crate::cam::CamTool,
    ) -> Result<(f64, Option<f64>), String> {
        let OperationKind::HelicalBore { pitch, angle, .. } = &op.kind else {
            return Err("The operation is not a Helical Bore.".to_owned());
        };
        let pitch = self.cam_value(pitch, ValueKind::Length)?;
        let angle = self.cam_value(angle, ValueKind::Angle)?;
        Ok((
            pitch.unwrap_or_else(|| default_step_down(&op.kind, tool).value),
            angle.or(if pitch.is_none() {
                Some(BORE_ANGLE)
            } else {
                None
            }),
        ))
    }

    fn cam_ramp_feed(
        &self,
        op: &CamOperation,
        feed: f64,
        plunge: f64,
    ) -> Result<Option<f64>, String> {
        Ok(
            match self.cam_value(&op.cutting.ramp_feed, ValueKind::Length)? {
                Some(v) if v.is_finite() && v > 0.0 => Some(v),
                Some(_) => return Err("The ramp feed must be more than zero.".to_owned()),
                None => op
                    .cutting
                    .ramp_from_feed
                    .then(|| self.cam_ramp_share(op, feed, plunge).0),
            },
        )
    }

    fn cam_ramp_share(&self, op: &CamOperation, feed: f64, plunge: f64) -> (f64, bool) {
        let share = feed * crate::cam::RAMP_SHARE;
        let angle = match &op.entry {
            Some(Entry::Ramp { angle } | Entry::Helix { angle, .. }) => {
                angle.evaluate(self.parameters(), ValueKind::Angle).ok()
            }
            _ => None,
        };
        match angle.map(|a| plunge / a.to_radians().sin()) {
            Some(steepest) if steepest > 0.0 && steepest < share - 1e-9 => (steepest, true),
            _ => (share, false),
        }
    }

    fn cam_op_levels(&self, op: &CamOperation, sf: &SetupFrame) -> Result<OpLevels, String> {
        let top = self
            .cam_value(&op.depths.top, ValueKind::Length)?
            .unwrap_or(sf.stock_max[2]);
        let clearance = self
            .cam_value(&op.heights.clearance, ValueKind::Length)?
            .unwrap_or(sf.safe_z);
        // A Clearance Height below the Clamp Height raised to it (the
        // clamp wins, with a note).
        let clearance = sf.clamp_z.map_or(clearance, |c| clearance.max(c));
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

    fn cam_tap_room(op: &CamOperation, tool: &CamTool) -> Option<f64> {
        match (&op.kind, &tool.shape) {
            (OperationKind::Drill { rigid_tapping, .. }, ToolKind::Tap { pitch, .. })
                if rigid_tapping.unwrap_or(true) =>
            {
                Some(PITCHES_ABOVE * pitch)
            }
            _ => None,
        }
    }

    fn cam_op_levels_with(
        &self,
        op: &CamOperation,
        sf: &SetupFrame,
        tool: Option<&CamTool>,
    ) -> Result<OpLevels, String> {
        let mut levels = self.cam_op_levels(op, sf)?;
        if op.heights.retract.is_none()
            && let Some(room) = tool.and_then(|t| Self::cam_tap_room(op, t))
        {
            levels.retract = levels
                .retract
                .max((levels.top + room).min(levels.clearance));
        }
        Ok(levels)
    }

    fn cam_compute_with(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        machine: &CamMachine,
        op: &CamOperation,
        outlines: Option<Outlines>,
        done: &[Computed],
    ) -> Result<MilledOperation, String> {
        // The planning asks whether Cancel was pressed; what it gives then is
        // no toolpath, whatever it is.
        let asking = self.monitor().cloned().map(|monitor| {
            std::sync::Arc::new(move || monitor.is_cancelled()) as engine::stop::Asking
        });
        let _stop = engine::stop::stop_when(asking);
        let stopped = || match engine::stop::asked() {
            true => Err(engine::stop::STOPPED.to_owned()),
            false => Ok(()),
        };
        stopped()?;
        let made = self.cam_compute_raw(setup, sf, machine, op, outlines, done);
        stopped()?;
        let mut milled = made?;
        // The Clamp Height: every move across that is
        // not a cut lifted to it, the cuts as they are.
        if let Some(clamp) = sf.clamp_z {
            let (path, lifted) = engine::clamp::lift_to_clamp(&milled.program.toolpath, clamp);
            milled.program.toolpath = path;
            let at = (clamp * 1000.0).round() / 1000.0;
            if let Some(typed) = self.cam_value(&op.heights.clearance, ValueKind::Length)?
                && typed < clamp - 1e-9
            {
                let typed = (typed * 1000.0).round() / 1000.0;
                milled.notes.push(crate::notice::said(
                    format!(
                        "Its Clearance Height Z{typed} mm is below the setup's Clamp Height: raised to Z{at} mm."
                    ),
                    format!(
                        "Its Clearance Height Z{typed} is below the setup's Clamp Height: raised to Z{at}."
                    ),
                ));
            }
            if lifted > 0 {
                let s = if lifted == 1 { "" } else { "s" };
                milled.notes.push(crate::notice::said(
                    format!("Clamp Height: {lifted} move{s} across lifted to Z{at} mm."),
                    format!("Clamp Height: {lifted} move{s} across lifted to Z{at}."),
                ));
            }
        }
        Ok(milled)
    }

    fn cam_compute_raw(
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
        // A tap in a taper pipe thread's hole, with that thread's tap drill
        // (mitcad#7220).
        let of_holes = self.cam_tap_of_holes(setup, sf, op, tool);
        let tool = of_holes.as_ref().unwrap_or(tool);
        // Router Edge milling cuts with the Router Edge's own router bit,
        // shaped ones too (mitcad#2604, step 7).
        let mut engine_tool = match op.kind {
            OperationKind::RouterEdge { .. } => tool.engine_router()?,
            // A drilling taps with a tap (H2b), as its tap drill; reams and
            // bores with a reamer or a boring head (H2c).
            OperationKind::Drill { .. }
                if matches!(
                    tool.shape,
                    ToolKind::Tap { .. } | ToolKind::Reamer | ToolKind::BoringHead { .. }
                ) =>
            {
                tool.engine_hole_tool()?
            }
            // Thread Milling's engine tool follows from the thread's depth.
            OperationKind::ThreadMill { .. } => tool.engine_thread_mill(0.0)?,
            // A Deburr from below.
            OperationKind::Deburr { .. } if tool.cuts_from_below() => tool.engine_undercut()?,
            _ => tool.engine_for(&op.kind)?,
        };
        // The spindle's way: a tapping's the tap's hand (H2b), a Thread
        // Milling's the cutter's (both below).
        let mut spindle = op.spindle;
        // What its empty fields take (mitcad#8008), as its panel shows it.
        let auto = self.cam_auto_cutting(setup, machine, op, tool);
        let defaults = auto.speeds;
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
        // feed: without one it takes the plunge feed (a Spot
        // with speed and plunge feed was refused).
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
            OperationKind::Rest { .. } | OperationKind::Texture { skip_air: true, .. } => {
                self.cam_rest_stock(setup, sf, machine, op, tool.diameter, done)?
            }
            _ => None,
        };
        let unrolled = outlines.is_some();
        // Adaptive Clearing's Rest Machining: what those operations cut,
        // as their tools went.
        let rest_program = match op.kind {
            OperationKind::Adaptive { rest: Some(_), .. }
            | OperationKind::Roughing3d {
                adaptive: true,
                rest: Some(_),
                ..
            } => self.cam_rest_program(setup, sf, machine, op, done)?,
            _ => None,
        };
        let before: Vec<EarlierCut> = rest_program
            .iter()
            .flat_map(|p| &p.operations)
            .map(|o| EarlierCut {
                tool: &o.tool,
                path: &o.toolpath,
            })
            .collect();
        // Outlines given: a live tool's, unrolled or wrapped onto a
        // diameter, which the flat setup's part does not describe (no
        // open sides run out, no holes cut over).
        let flat = outlines.is_none();
        let outlines = match outlines {
            Some(outlines) => outlines,
            None => self.cam_area_outlines(setup, op, sf)?.0,
        };
        let OpLevels {
            top,
            clearance,
            retract,
            feed: feed_height,
        } = self.cam_op_levels_with(op, sf, Some(tool))?;
        // Between cuts the tool travels at the Clearance Height: at or below
        // the stock's top it would go through the stock.
        let stock_top = sf.stock_max[2];
        if flat && machine.machine.lathe.is_none() && clearance <= stock_top + 1e-9 {
            let rounded = |v: f64| (v * 1000.0).round() / 1000.0;
            return Err(format!(
                "The Clearance Height Z{} mm must be above the stock's top, Z{} mm.",
                rounded(clearance),
                rounded(stock_top)
            ));
        }
        let stepover = self.cam_value(&op.stepover, Length)?;
        let stock_to_leave = self.cam_value(&op.stock_to_leave, Length)?.unwrap_or(0.0);
        let step_down = self
            .cam_value(&op.depths.step_down, Length)?
            .or(auto.step_down())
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
        let mut cutting = json!({"spindle_rpm": rpm, "feed": feed, "plunge_feed": plunge});
        // The Ramp Feedrate (RF1): only when there is one, so that an older
        // operation's input is as before (its ramps at the plunge feed).
        if let Some(ramp) = self.cam_ramp_feed(op, feed, plunge)? {
            cutting["ramp_feed"] = json!(ramp);
        }
        let depths = |bottom: f64| json!({"top": top, "bottom": bottom, "step_down": step_down});
        // Axial (floor) Stock to Leave: the bottom raised by it; left out,
        // the bottom as it is. 3D Roughing and Horizontal Finishing raise
        // each floor by it in the engine.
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
        let mut extra = self.cam_engine_options(op, tool.end_size().0)?;
        // What is in the air for its Slot Feedrate (mitcad#8014): outside the
        // stock, whose top is looked at where it is no box. Round a spindle
        // axis the outlines are not in its place: material everywhere.
        let mut stock_shape = None;
        if let Some(slot) = extra.get_mut("slot_feed")
            && flat
            && machine.machine.lathe.is_none()
        {
            slot["stock"] = json!([sf.stock_min, sf.stock_max]);
            if matches!(setup.stock, Stock::Body { .. } | Stock::Round { .. }) {
                let map = self.cam_stock_map(setup, sf, tool.diameter / 16.0, SLOT_STOCK_NODES)?;
                stock_shape = Some(std::sync::Arc::new(map));
            }
        }
        let in_stock = |slot: &Option<engine::ops::SlotFeed>| {
            slot.clone().map(|slot| engine::ops::SlotFeed {
                shape: stock_shape.clone(),
                ..slot
            })
        };
        // A Contour's or 2D Chamfer's Entry Positions (LK5a), in the work
        // plane.
        if matches!(
            op.kind,
            OperationKind::Contour { .. } | OperationKind::Chamfer2d { .. }
        ) && !op.entry_positions.is_empty()
        {
            let mut points = Vec::new();
            for input in &op.entry_positions {
                let CamInput::Point { at, occurrence, .. } = input else {
                    return Err(
                        "An entry position is a point: pick a vertex or a sketch point.".to_owned(),
                    );
                };
                let w = sf.frame.to_work(self.cam_point(at, occurrence)?);
                points.push([w[0], w[1]]);
            }
            extra.insert("entry_points".to_owned(), json!(points));
        }
        // A Contour's tabs at their positions (mitcad#6197), in the work
        // plane; on a lathe's diameter its outlines are unrolled, where a
        // picked point has no one place.
        if let OperationKind::Contour { side, .. } = &op.kind
            && let Some(positions) = op.tabs.as_ref().and_then(|t| t.positions.as_ref())
        {
            if unrolled {
                return Err(
                    "Tabs cannot be placed at positions round the spindle axis: lay them out by count or by spacing."
                        .to_owned(),
                );
            }
            let points = self.cam_tab_points(sf, op, *side, positions)?;
            if let Some(tabs) = extra.get_mut("tabs") {
                tabs["layout"]["points"] = json!(points);
            }
        }
        // Adaptive Clearing's Predrill Positions, in the work plane, and
        // what became of each: used, or why not.
        let mut drilled: Vec<([f64; 2], Drilled)> = Vec::new();
        if !op.predrill_positions.is_empty() && machine.machine.lathe.is_some() {
            return Err(
                "Predrill Positions are for an Adaptive Clearing on a mill setup.".to_owned(),
            );
        }
        for input in &op.predrill_positions {
            let CamInput::Point { at, occurrence, .. } = input else {
                return Err(PREDRILL_POINT.to_owned());
            };
            let w = sf.frame.to_work(self.cam_point(at, occurrence)?);
            drilled.push(([w[0], w[1]], Drilled::Elsewhere));
        }
        if !drilled.is_empty() {
            let points: Vec<[f64; 2]> = drilled.iter().map(|d| d.0).collect();
            extra.insert("predrill".to_owned(), json!(points));
        }
        let mut resolved_bottom = None;
        // The picked outlines left out, in words (mitcad#5835), first.
        let mut notes: Vec<String> = outlines.left_out.clone();
        // Its own values together are more than the spindle gives.
        notes.extend(auto.over_power());
        if rest_program.is_some() && before.is_empty() {
            notes.push(REST_AFTER_NONE.to_owned());
        }
        // What the bigger tool or the clearance tools before it cut, for the
        // ways straight down: a Rest Machining's areas after a bigger tool,
        // and a V-Carve Clearance's stock.
        let mut bigger_tool: Vec<RestOp> = Vec::new();
        let mut clearance_stock: Option<HeightMap> = None;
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
        let mut toolpath = match &op.kind {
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
                // A face mill does not cut at its center: it comes down only
                // clear of the stock (mitcad#8001).
                let face_mill = matches!(tool.shape, ToolKind::FaceMill { .. });
                if face_mill && unrolled {
                    return Err(format!(
                        "Tool {} is a face mill, which does not cut at its center: round the spindle axis it has no way down clear of the stock. Choose a flat or bull nose end mill.",
                        tool.number
                    ));
                }
                // Of the stock at every copy of the setup's patterns, as seen
                // from each copy of its own.
                let (own, places) = match face_mill {
                    true => (
                        self.cam_own_places(setup, sf, op)?,
                        self.cam_stock_places(setup, sf)?,
                    ),
                    false => (Vec::new(), Vec::new()),
                };
                let stock = own.iter().flat_map(|from| {
                    let back = from.back().at();
                    places.iter().map(move |place| engine::ops::StockOutline {
                        corners: place
                            .corners(
                                [sf.stock_min[0], sf.stock_min[1]],
                                [sf.stock_max[0], sf.stock_max[1]],
                            )
                            .map(back),
                        own: place.is_near(from, 1e-6),
                    })
                });
                run_placed::<FaceOp>(
                    json!({"min": min, "max": max, "depths": depths(bottom), "heights": heights,
                           "stepover": stepover, "cutting": cutting,
                           "along_y": along_y, "one_way": one_way}),
                    &extra,
                    Some(&sf.frame),
                    |o| {
                        let path = engine::ops::face(o, &engine_tool)?;
                        if face_mill {
                            engine::ops::check_ways_down(&path, &engine_tool, stock_top, stock)?;
                        }
                        Ok(path)
                    },
                )?
            }
            OperationKind::Contour { side, .. } => {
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
                        let o = ContourOp {
                            slot_feed: in_stock(&o.slot_feed),
                            ..o.clone()
                        };
                        engine::ops::contour_with_part(&o, &engine_tool, &part)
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
                    // Adaptive Clearing runs it out to the stock without
                    // the tick too; a Pocket needs the tick.
                    if !op.stock_contours && !matches!(op.kind, OperationKind::Adaptive { .. }) {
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
                let open_chains =
                    if op.stock_contours || matches!(op.kind, OperationKind::Adaptive { .. }) {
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
                // Each area: its region, its height, whether it is cleared
                // as with Stock Contours, and what it was picked as.
                let areas: Vec<(Region, f64, bool, AreaSource)> = if matches!(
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
                    .map(|a| (a.region, a.z, a.open, AreaSource::Other))
                    .collect()
                } else if matches!(op.kind, OperationKind::Adaptive { .. })
                    && !open_chains.is_empty()
                {
                    // Adaptive Clearing's open chains without Stock
                    // Contours: run out to the stock, planned as
                    // with it; the other areas as picked.
                    let (chain_areas, rest) = self.open_chain_areas(
                        setup,
                        sf,
                        &outlines.regions,
                        &open_chains,
                        &bottom_of,
                        tool.diameter / 2.0 + stock_offset.unwrap_or(0.0),
                        op.extension_method.unwrap_or_default(),
                    )?;
                    rest.into_iter()
                        .map(|i| {
                            let (r, z) = outlines.regions[i].clone();
                            (r, z, false, outlines.region_sources[i])
                        })
                        .chain(
                            chain_areas
                                .into_iter()
                                .map(|a| (a.region, a.z, a.open, AreaSource::Other)),
                        )
                        .collect()
                } else {
                    outlines
                        .regions
                        .iter()
                        .zip(&outlines.region_sources)
                        .map(|((r, z), &source)| (r.clone(), *z, false, source))
                        .collect()
                };
                // Adaptive Clearing without Stock Contours: the part, read
                // once for its areas' open sides.
                let mut open_part = None;
                // Areas Adaptive Clearing cannot clear, the others cut: the
                // refusal of each, and its words.
                let mut refused: Vec<(String, String)> = Vec::new();
                for (picked, z, stock_contours, source) in &areas {
                    let (z, stock_contours) = (*z, *stock_contours);
                    let bottom = bottom_of(z)?;
                    let unticked_adaptive =
                        matches!(op.kind, OperationKind::Adaptive { .. }) && !stock_contours;
                    // On the flat setup's areas only.
                    let flat_unticked = flat && unticked_adaptive;
                    // Unticked Adaptive Clearing: a picked face's
                    // holes cut over (its loops nothing of the part stands
                    // in above the bottom); inside a closed chain of the
                    // model's edges or a sketch profile the part's bosses
                    // gone round, the chain refused where the part still
                    // stands inside it. A Pocket without Stock Contours
                    // cuts over a picked face's holes too.
                    let pocket_face = flat
                        && !stock_contours
                        && matches!(op.kind, OperationKind::Pocket)
                        && *source == AreaSource::Face;
                    let cut_over;
                    let region = if flat_unticked || pocket_face {
                        cut_over = self.adaptive_area(
                            setup,
                            sf,
                            &mut open_part,
                            picked,
                            *source,
                            pocket_face,
                            bottom,
                            tool.diameter / 2.0 + stock_offset.unwrap_or(0.0),
                        )?;
                        &cut_over
                    } else {
                        picked
                    };
                    if pocket_face
                        && region.islands.len() < picked.islands.len()
                        && !notes.iter().any(|n| n == HOLES_CUT_OVER)
                    {
                        notes.push(HOLES_CUT_OVER.to_owned());
                    }
                    // An open pocket run out to the stock by the Extension
                    // Method and cleared from outside it in, as with Stock
                    // Contours, whenever that plans.
                    let run_out = if flat_unticked {
                        self.open_pocket_region(
                            setup,
                            sf,
                            &mut open_part,
                            region,
                            bottom,
                            tool.diameter / 2.0 + stock_offset.unwrap_or(0.0),
                            op.extension_method.unwrap_or_default(),
                        )?
                    } else {
                        None
                    };
                    // Else its areas open on the stock's edge are also
                    // planned from the air past it in (the same material);
                    // the quicker of the two plans is kept.
                    let open_sides = if unticked_adaptive {
                        self.open_sides_region(
                            setup,
                            sf,
                            &mut open_part,
                            region,
                            bottom,
                            tool.diameter / 2.0 + stock_offset.unwrap_or(0.0),
                        )?
                    } else {
                        None
                    };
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
                            let mut pocket = read::<PocketOp>(value, &extra)?;
                            pocket.finish.slot_feed = in_stock(&pocket.finish.slot_feed);
                            by_depth.push(pocket);
                            Toolpath::default()
                        }
                        // A refusal about a place (Stock Contours with no
                        // way in from outside the stock) shows it.
                        OperationKind::Pocket => {
                            let mut value = value;
                            value["stepover"] = json!(stepover);
                            run_placed::<PocketOp>(value, &extra, Some(&sf.frame), |o| {
                                let mut o = o.clone();
                                o.finish.slot_feed = in_stock(&o.finish.slot_feed);
                                engine::ops::pocket(&o, &engine_tool)
                            })?
                        }
                        // Adaptive clearing is the engine's pocket with its
                        // `adaptive` option (phase 2, part b): its maximum
                        // engagement, the engine's 45 degrees when left out
                        // (mitcad#2824).
                        OperationKind::Adaptive { .. } => {
                            // Whether the area planned last, the one that is
                            // cut, is too large to be measured.
                            let too_large = std::cell::Cell::new(false);
                            let sized = |o: &PocketOp| {
                                too_large.set(engine::ops::too_large_to_measure(o, &engine_tool));
                            };
                            // The whole area, or what was left of it.
                            let clear = |o: &PocketOp| {
                                sized(o);
                                match before.is_empty() {
                                    true => engine::ops::pocket(o, &engine_tool),
                                    false => engine::ops::pocket_after(o, &engine_tool, &before),
                                }
                            };
                            let mut value = value;
                            let settings = op.kind.adaptive_settings().unwrap_or_default();
                            let mut adaptive =
                                self.cam_adaptive_json(&settings, tool, &machine.machine, feed)?;
                            // Minimum Ramp Diameter empty: a fifth of the
                            // tool (no more than the helix itself).
                            let helix = extra.get("entry").and_then(|e| e["radius"].as_f64());
                            if let (None, Some(radius)) = (&settings.min_ramp_diameter, helix) {
                                let least = default_min_ramp(tool.diameter).value;
                                adaptive["min_ramp_diameter"] = json!(least.min(2.0 * radius));
                            }
                            value["adaptive"] = adaptive;
                            let whole: Option<PocketOp> = read(value.clone(), &extra).ok();
                            // The open pocket run out to the stock,
                            // planned as with Stock Contours: ways down
                            // only in the air outside the stock.
                            let from_outside = run_out.as_ref().and_then(|opened| {
                                let mut value = value.clone();
                                value["region"] = json!(opened);
                                value["stock_contours"] = json!([
                                    [sf.stock_min[0], sf.stock_min[1]],
                                    [sf.stock_max[0], sf.stock_max[1]]
                                ]);
                                if let Some(offset) = stock_offset {
                                    value["stock_offset"] = json!(offset);
                                }
                                run_placed::<PocketOp>(value, &extra, Some(&sf.frame), clear).ok()
                            });
                            // From the air past the open sides, where every
                            // part of the area has a way in from there.
                            let on_the_edge =
                                open_sides.as_ref().filter(|_| from_outside.is_none());
                            let from_air = on_the_edge.and_then(|opened| {
                                let mut value = value.clone();
                                value["region"] = json!(opened);
                                value["stock_contours"] = json!([
                                    [sf.stock_min[0], sf.stock_min[1]],
                                    [sf.stock_max[0], sf.stock_max[1]]
                                ]);
                                if let Some(offset) = stock_offset {
                                    value["stock_offset"] = json!(offset);
                                }
                                let o: PocketOp = read(value, &extra).ok()?;
                                sized(&o);
                                match before.is_empty() {
                                    true => engine::ops::adaptive_open_sides(&o, &engine_tool),
                                    false => {
                                        engine::ops::open_sides_after(&o, &engine_tool, &before)
                                    }
                                }
                                .ok()
                                .flatten()
                            });
                            // A refusal about a place (Stock Contours
                            // coming down onto uncut stock) shows it. An area
                            // too small for the helix is left, and told.
                            let left_out = std::cell::RefCell::new(None);
                            let why_not = std::cell::RefCell::new(String::new());
                            let inside = |value| {
                                // (As with Stock Contours it comes down outside.)
                                #[cfg(any(test, feature = "testing"))]
                                {
                                    if !stock_contours {
                                        crate::cam::count_planned_inside();
                                    }
                                }
                                run_placed::<PocketOp>(value, &extra, Some(&sf.frame), |o| {
                                    sized(o);
                                    let (path, told) =
                                        engine::ops::pocket_leaving(o, &engine_tool, &before)
                                            .inspect_err(|e| {
                                                why_not.replace(e.message.clone());
                                            })?;
                                    *left_out.borrow_mut() = told;
                                    Ok(path)
                                })
                            };
                            // Whatever can be reached from outside the
                            // stock is cleared from there: the run-out, where it
                            // plans (it clears the open pocket out past the
                            // part's edge), else the plan from the open sides
                            // on the stock's edge; the one from a helix inside
                            // only when neither plans. Ramping into the
                            // material wears the tool (about halves its
                            // life), and the plans inside clear less, so
                            // their times are no measure.
                            let from_outside = from_outside.or(from_air);
                            let outside = from_outside.is_some();
                            // (An open chain is run out without the tick too.)
                            let unasked = outside || (stock_contours && !op.stock_contours);
                            let planned = match from_outside {
                                Some(path) => Ok(path),
                                None => inside(value),
                            };
                            let path = match planned {
                                Err(e) if areas.len() > 1 => {
                                    if let Some(o) = &whole {
                                        for (p, what) in &mut drilled {
                                            what.unused(o, *p, "its area is left uncut");
                                        }
                                    }
                                    refused.push((e, why_not.into_inner()));
                                    continue;
                                }
                                planned => {
                                    let path = planned?;
                                    if let Some((told, why)) = left_out.into_inner() {
                                        if !told.left.is_empty() {
                                            notes.push(left_for_why(told.left.len(), &why.message));
                                        }
                                        notes.extend(over_the_load(told.over));
                                        notes.extend(a_smaller_radius(told.radius));
                                    }
                                    path
                                }
                            };
                            // What the pick does not show is told: where the
                            // tool goes beside the area, and over what in it.
                            let over_holes = *source == AreaSource::Face
                                && region.islands.len() < picked.islands.len();
                            for (told, words) in
                                [(unasked, FROM_OUTSIDE), (over_holes, HOLES_CUT_OVER)]
                            {
                                if told
                                    && !path.moves.is_empty()
                                    && !notes.iter().any(|n| n == words)
                                {
                                    notes.push(words.to_owned());
                                }
                            }
                            if let Some(o) = &whole {
                                for (p, what) in &mut drilled {
                                    what.at(o, &path, &engine_tool, *p, outside);
                                }
                            }
                            // Too large an area to measure: neither its load
                            // nor what is below is known.
                            if too_large.get() && !path.moves.is_empty() {
                                told_once(&mut notes, NOT_MEASURED);
                            }
                            // So is a way straight down for want of room for
                            // the helix.
                            if let Some(o) = &whole {
                                let at =
                                    engine::ops::straight_down(o, &path, &engine_tool, &before);
                                // (On the first level, as it looks.)
                                let z = o.depths.levels().ok().and_then(|l| l.first().copied());
                                notes.extend(goes_straight_down(
                                    &at,
                                    z.unwrap_or(bottom),
                                    &sf.frame,
                                ));
                            }
                            // What it leaves is said, not left to be found
                            // at the machine.
                            let left = whole.and_then(|o| match before.is_empty() {
                                true => engine::ops::left_for_smaller_tool(&o, &path, &engine_tool),
                                false => engine::ops::left_after(&o, &path, &engine_tool, &before),
                            });
                            notes.extend(
                                left.map(|n| placed_note(n.message, n.detail, n.at, &sf.frame)),
                            );
                            path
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
                            run::<RestOp>(value, &extra, |o| {
                                bigger_tool.push(o.clone());
                                engine::ops::rest(o, &engine_tool)
                            })?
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
                notes.extend(
                    drilled
                        .iter()
                        .map(|(p, what)| what.note(*p, top, &sf.frame)),
                );
                if let Some((e, why)) = refused.first() {
                    if all.moves.is_empty() && before.is_empty() {
                        return Err(e.clone());
                    }
                    notes.insert(0, left_for_why(refused.len(), why));
                } else if !before.is_empty() && all.moves.is_empty() {
                    notes.insert(0, REST_NOTHING.to_owned());
                }
                all
            }
            // 3-axis machining of the bodies' surfaces: once per boundary
            // picked, else within the stock's outline (roughing, raster,
            // round) or round everything (waterline).
            OperationKind::Roughing3d { .. }
            | OperationKind::RasterFinish { .. }
            | OperationKind::WaterlineFinish { .. }
            | OperationKind::RoundFinish { .. } => {
                let surface = self.cam_surface(setup, sf, op)?;
                let bottom = bottom_given.unwrap_or(sf.stock_min[2]);
                let within = self.cam_within(op, &outlines, &engine_tool, &mut notes)?;
                let boundaries: Vec<Value> = if !within.is_empty() {
                    within.iter().map(|w| json!(w.region)).collect()
                } else if matches!(op.kind, OperationKind::WaterlineFinish { .. })
                    // (Stock Contours: the tool comes in from beside the
                    // stock and goes round it.)
                    || (op.stock_contours
                        && matches!(op.kind, OperationKind::Roughing3d { adaptive: true, .. }))
                {
                    vec![Value::Null]
                } else {
                    let stock = Contour::rectangle(
                        [sf.stock_min[0], sf.stock_min[1]],
                        [sf.stock_max[0], sf.stock_max[1]],
                    );
                    vec![json!(Region::new(stock, Vec::new()))]
                };
                let degrees = |v: &Option<CamValue>| self.cam_value(v, ValueKind::Angle);
                // A round finishing's picked center (mitcad#6017).
                let centers = self.cam_round_centers(op, sf)?;
                let mut all = Toolpath::default();
                let mut areas = boundary::Areas::default();
                for (k, boundary) in boundaries.into_iter().enumerate() {
                    let path = match &op.kind {
                        OperationKind::Roughing3d {
                            adaptive,
                            settings,
                            fine_steps,
                            fine_step_down,
                            deep_first,
                            wide_where_shallow,
                            rest: _,
                        } => {
                            let mut value = json!({"boundary": boundary, "stepover": stepover,
                                       "direction": op.direction, "depths": depths(bottom),
                                       "heights": heights, "stock_to_leave": stock_to_leave,
                                       "floor_stock": axial,
                                       "cutting": cutting});
                            if *adaptive {
                                // An older design's, with nothing set, stays
                                // as it cut.
                                let plain = !fine_steps
                                    && !deep_first
                                    && !wide_where_shallow
                                    && before.is_empty()
                                    && !op.stock_contours
                                    && **settings == AdaptiveSettings::default();
                                value["adaptive"] = if plain {
                                    json!({})
                                } else {
                                    self.cam_adaptive_json(settings, tool, &machine.machine, feed)?
                                };
                                // Fine Stepdown; empty: a quarter of the
                                // step down.
                                if *fine_steps {
                                    let fine = self
                                        .cam_value(fine_step_down, Length)?
                                        .unwrap_or(step_down / 4.0);
                                    value["fine_step_down"] = json!(fine);
                                }
                                if *deep_first {
                                    value["deep_first"] = json!(true);
                                }
                                if *wide_where_shallow {
                                    value["wide_where_shallow"] = json!(true);
                                }
                                // Stock Contours: from the air beside the
                                // stock in.
                                if op.stock_contours {
                                    value["stock_contours"] = json!([
                                        [sf.stock_min[0], sf.stock_min[1]],
                                        [sf.stock_max[0], sf.stock_max[1]]
                                    ]);
                                    if let Some(offset) =
                                        self.cam_value(&op.stock_offset, Length)?
                                    {
                                        value["stock_offset"] = json!(offset);
                                    }
                                }
                            }
                            run::<Roughing3dOp>(value, &extra, |o| {
                                let mut told = None;
                                let made =
                                    engine::ops::roughing_after(o, &surface, &engine_tool, &before);
                                let path = areas.take(made.map(|(path, tells)| {
                                    told = Some(tells);
                                    path
                                }))?;
                                let told = told.unwrap_or_default();
                                if !told.left.is_empty() {
                                    notes.push(left_narrow(told.left.len()));
                                }
                                if !told.tight.is_empty() {
                                    notes.push(left_tight(told.tight.len()));
                                }
                                notes.extend(over_the_load(told.over));
                                notes.extend(a_smaller_radius(told.radius));
                                notes.extend(left_on_floors(&told.floors));
                                notes.extend(farther_apart(told.farther));
                                // (Deepest first, every area is measured.)
                                if told.unmeasured {
                                    told_once(&mut notes, NOT_MEASURED_3D);
                                }
                                Ok(path)
                            })?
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
                            |o| areas.take(engine::ops::raster(o, &surface, &engine_tool)),
                        )?,
                        // Its Ramp comes with the engine options (`extra`).
                        OperationKind::WaterlineFinish { slope, ramp: _ } => run::<WaterlineOp>(
                            json!({"boundary": boundary, "depths": depths(bottom),
                                   "heights": heights, "min_slope": degrees(slope)?,
                                   "stock_to_leave": stock_to_leave,
                                   "direction": op.direction, "cutting": cutting}),
                            &extra,
                            |o| areas.take(engine::ops::waterline(o, &surface, &engine_tool)),
                        )?,
                        OperationKind::RoundFinish {
                            pattern,
                            center: _,
                            outside_in,
                            stepover_radius,
                            slope,
                        } => {
                            let picked = within
                                .get(k)
                                .and_then(|w| outlines.regions.get(w.picked))
                                .map(|(r, _)| r);
                            run::<RoundOp>(
                                json!({"pattern": pattern, "outside_in": outside_in,
                                       "center": round::center_for(&centers, picked)?,
                                       "direction": op.direction, "boundary": boundary,
                                       "stepover": stepover,
                                       "stepover_radius": self.cam_value(stepover_radius, Length)?,
                                       "max_slope": degrees(slope)?,
                                       "top": top, "bottom": bottom, "heights": heights,
                                       "stock_to_leave": stock_to_leave, "cutting": cutting}),
                                &extra,
                                |o| {
                                    areas.take(engine::ops::round_finish(o, &surface, &engine_tool))
                                },
                            )?
                        }
                        _ => unreachable!("a 3-axis operation"),
                    };
                    all.moves.extend(path.moves);
                }
                notes.extend(areas.done()?);
                if !before.is_empty() && all.moves.is_empty() {
                    notes.insert(0, REST_NOTHING.to_owned());
                }
                let under = match op.kind {
                    OperationKind::Roughing3d { .. } => axial.unwrap_or(stock_to_leave),
                    _ => stock_to_leave,
                };
                notes.extend(held_by_the_shank(
                    &surface,
                    &engine_tool,
                    [stock_to_leave, under],
                    &all,
                )?);
                all
            }
            // Rows on the shallow ground, levels round the walls.
            OperationKind::SlopeFinish { .. } => {
                let boundaries: Vec<Value> = self
                    .cam_within(op, &outlines, &engine_tool, &mut notes)?
                    .iter()
                    .map(|w| json!(w.region))
                    .collect();
                self.cam_slope(
                    setup,
                    sf,
                    op,
                    &boundaries,
                    &json!({"direction": op.direction, "top": top,
                            "bottom": bottom_given.unwrap_or(sf.stock_min[2]),
                            "heights": heights, "stock_to_leave": stock_to_leave,
                            "cutting": cutting, "fast_feed": machine.machine.max_feed,
                            "lowest_way": sf.clamp_z}),
                    &extra,
                    &engine_tool,
                    &mut notes,
                )?
            }
            // The level areas, each at its own height (mitcad#6015).
            OperationKind::HorizontalFinish => self.cam_horizontal(
                setup,
                sf,
                op,
                &json!({"stepover": stepover, "direction": op.direction, "top": top,
                        "bottom": bottom_given.unwrap_or(sf.stock_min[2]),
                        "heights": heights, "stock_to_leave": stock_to_leave,
                        "floor_stock": axial.unwrap_or(0.0), "cutting": cutting}),
                &extra,
                &engine_tool,
                &mut notes,
            )?,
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
                rigid_tapping,
                already_drilled,
            } => {
                if outlines.points.is_empty() {
                    return Err(
                        "The drilling has no holes: pick points, hole edges or hole faces."
                            .to_owned(),
                    );
                }
                let mut bottom = resolve_bottom(&|| self.cam_drill_bottom(setup, op, sf, top))?;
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
                let is_tap = matches!(tool.shape, ToolKind::Tap { .. });
                let kind = match cycle {
                    // A tap taps (H2b), a reamer reams and a boring head
                    // bores (H2c), also in a drilling with no cycle (no
                    // older design has one: they were refused).
                    None if tool.finishes_holes() => {
                        Some(DrillCycleType::auto_for(&tool.shape, 0.0, tool.diameter))
                    }
                    None => None,
                    Some(DrillCycleType::Auto) => Some(DrillCycleType::auto_for(
                        &tool.shape,
                        top - bottom,
                        tool.diameter,
                    )),
                    Some(other) => Some(*other),
                };
                let tapping = kind == Some(DrillCycleType::Tapping);
                if tapping != is_tap {
                    return Err(if is_tap {
                        "A tap only taps: choose Tapping (or Auto) as the Cycle Type.".to_owned()
                    } else {
                        "Tapping cuts with a tap: choose a tap as the tool.".to_owned()
                    });
                }
                if tapping && *tip_through {
                    return Err("Drill Tip Through Bottom is for drills: a tap goes to the \
                                bottom as given."
                        .to_owned());
                }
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
                    // A floating holder's dwell at the bottom; rigid: none.
                    Some(DrillCycleType::Tapping) => (
                        false,
                        false,
                        if rigid_tapping.unwrap_or(true) {
                            0.0
                        } else {
                            dwell_s
                        },
                    ),
                    // H2c: the dwell at the bottom, if any.
                    Some(DrillCycleType::Reaming) => (false, false, 0.0),
                    Some(DrillCycleType::Boring | DrillCycleType::StopBoring) => {
                        (false, false, dwell_s)
                    }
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
                // Auto Top and Retract Height: down to where the earlier
                // operations cut the stock about the holes (never
                // through uncut stock).
                if op.depths.top.is_none()
                    && op.heights.retract.is_none()
                    && let Some(cleared) = self.cam_drill_cleared_top(
                        setup,
                        sf,
                        machine,
                        op,
                        tool,
                        &outlines.points,
                        top,
                        bottom,
                        done,
                    )
                {
                    let z = (cleared * 1000.0).round() / 1000.0;
                    if cleared > bottom + 1e-6 {
                        drill["depths"]["top"] = json!(cleared);
                        let above = Self::cam_tap_room(op, tool)
                            .map_or(RETRACT_ABOVE_TOP, |room| room.max(RETRACT_ABOVE_TOP));
                        drill["heights"]["retract"] = json!((cleared + above).min(clearance));
                        notes.push(crate::notice::said(
                            format!("Starts at Z{z} mm, where the earlier operations cut the stock down to (Auto Top)."),
                            format!("Starts at Z{z}, where the earlier operations cut the stock down to (Auto Top)."),
                        ));
                    } else {
                        // Cut below its Bottom already: it keeps the
                        // stock's top, as before, and says it cuts air.
                        notes.push(crate::notice::said(
                            format!("The earlier operations already cut the stock down to Z{z} mm here, below this drilling's Bottom: it only drills air."),
                            format!("The earlier operations already cut the stock down to Z{z} here, below this drilling's Bottom: it only drills air."),
                        ));
                    }
                }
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
                // H2c: how a reaming or boring comes out of the hole.
                match kind {
                    Some(DrillCycleType::Reaming | DrillCycleType::Boring) => {
                        drill["bore"] = json!("feed");
                    }
                    Some(DrillCycleType::StopBoring) => {
                        drill["bore"] = json!("stop_spindle");
                        notes.push(
                            "The tool comes out at the rapid with the spindle turning, which can mark the bore's wall. Boring comes out at the feed."
                                .to_owned(),
                        );
                    }
                    _ => {}
                }
                // H2b: the tap's pitch and hand, the feed the speed times
                // the pitch; the spindle turns the tap's way.
                if let ToolKind::Tap {
                    pitch, left_hand, ..
                } = tool.shape
                {
                    drill["tap"] = json!({"pitch": pitch, "left_hand": left_hand,
                                          "rigid": rigid_tapping.unwrap_or(true)});
                    spindle = if left_hand {
                        SpindleDirection::Ccw
                    } else {
                        SpindleDirection::Cw
                    };
                }
                // B1: from hole to hole along the retract height where
                // the stock and the fixtures leave room (on a mill; when
                // the check can't be made, up to the clearance height as
                // before).
                // With a Clamp Height none: up to the clearance height (at
                // or above it) between holes.
                let hops = if self.cam_on_lathe(setup) || sf.clamp_z.is_some() {
                    None
                } else {
                    self.cam_drill_hops(setup, sf, machine, op, tool.number, &engine_tool)
                        .ok()
                };
                // The room under a rigid tap on LinuxCNC (mitcad#6477).
                if tapping && bottom > sf.stock_min[2] + 1e-6 {
                    let dialect = setup
                        .dialect
                        .as_deref()
                        .unwrap_or(&machine.machine.controller);
                    let rigid = rigid_tapping.unwrap_or(true);
                    let taps = match self.cam_my_post(dialect, false) {
                        Ok(Some((post, _))) => post.tapping(rigid),
                        _ => engine::dialect(dialect).and_then(|d| d.tapping(rigid)),
                    };
                    if taps == Some(engine::post::Tapping::Synchronised) {
                        notes.push(RIGID_TAP_RUNS_ON.to_owned());
                    }
                }
                // Deeper than the flutes: a note, not a refusal.
                let deep = drill["depths"]["top"]
                    .as_f64()
                    .zip(drill["depths"]["bottom"].as_f64());
                // A height typed, or the clearance, may leave a rigid tap less.
                let over = drill["heights"]["retract"]
                    .as_f64()
                    .zip(drill["depths"]["top"].as_f64())
                    .map(|(from, top)| from - top);
                if let (Some(room), Some(over)) = (Self::cam_tap_room(op, tool), over)
                    && over < room - 1e-6
                {
                    let mm = |v: f64| (v * 100.0).round() / 100.0;
                    notes.push(format!(
                        "The tap starts {} mm above the hole. A rigid tap needs about {} mm, three of its pitches, to get in step with the spindle: raise the Retract Height.",
                        mm(over),
                        mm(room)
                    ));
                }
                let path = run::<DrillOp>(drill, &extra, |o| {
                    engine::ops::drill_with(o, &engine_tool, hops.as_ref())
                })?;
                if let Some((top, low)) = deep
                    && tool.flute_length > 0.0
                    && top - low > tool.flute_length + 1e-9
                {
                    let deep = ((top - low) * 1000.0).round() / 1000.0;
                    let from = (top * 1000.0).round() / 1000.0;
                    let flutes = tool.flute_length;
                    notes.push(crate::notice::said(
                        format!("The holes go {deep} mm deep from Z{from} mm, past the tool's {flutes} mm flutes: check the chips clear and the holder keeps off the part."),
                        format!("The holes go {deep} mm deep from Z{from}, past the tool's {flutes} mm flutes: check the chips clear and the holder keeps off the part."),
                    ));
                }
                // H3: a tap, a reamer or a boring head only goes where the
                // earlier operations drilled (none cuts from solid).
                if !*already_drilled && tool.pre_hole_diameter().is_some() {
                    self.cam_check_drilled_first(
                        setup,
                        sf,
                        machine,
                        op,
                        tool,
                        &outlines.points,
                        bottom,
                        done,
                    )?;
                }
                path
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
            // V-Carve (mitcad#5828): the picked areas' centre lines, as deep
            // as they are wide, each from its own height (a face's, a
            // sketch's plane) or from the operation's Top when it is set.
            OperationKind::VCarve {
                start_depth,
                flat_depth,
                sharp_corner_angle,
                tolerance,
                flat_stepover,
                preserve_order,
                corner_sharpen,
            } => {
                if !on_mill {
                    return Err("A V-Carve is cut on a mill.".to_owned());
                }
                // A countersink's cone is a V-bit's to the engine, but it
                // does not engrave.
                if matches!(tool.shape, crate::cam::ToolKind::Countersink { .. }) {
                    return Err(
                        "A V-Carve needs an engraving cutter or a chamfer mill (a V-bit)."
                            .to_owned(),
                    );
                }
                if outlines.regions.is_empty() {
                    // Every curve picked was left out (mitcad#5917): why.
                    if let Some(why) = outlines.left_out.first() {
                        return Err(why.clone());
                    }
                    return Err(
                        "The V-Carve has no closed outlines to carve: pick faces, sketch profiles, sketch curves or a text."
                            .to_owned(),
                    );
                }
                let top_given = op.depths.top.is_some();
                // A letter of a text goes with its character and height
                // (mitcad#5836).
                let areas: Vec<Value> = outlines
                    .regions
                    .iter()
                    .enumerate()
                    .map(|(k, (r, z))| {
                        let mut area =
                            json!({"region": r, "top": if top_given { top } else { *z }});
                        if let Some(letter) = outlines.letters.get(&k) {
                            area["letter"] = json!(letter);
                        }
                        area
                    })
                    .collect();
                let mut value = json!({"areas": areas, "direction": op.direction,
                                       "heights": heights, "cutting": cutting,
                                       "preserve_order": preserve_order});
                // Its clearance tools before it (VC4) and Corner Sharpen
                // (VC5, mitcad#5834), only when some, so that a V-Carve
                // without them reads as before.
                let cleared_by = self.cam_v_carve_cleared_by(setup, Some(machine), op);
                if !cleared_by.is_empty() {
                    value["cleared_by"] = json!(cleared_by);
                }
                if *corner_sharpen {
                    value["corner_sharpen"] = json!(true);
                }
                for (key, given, kind) in [
                    ("start_depth", start_depth, Length),
                    ("flat_depth", flat_depth, Length),
                    ("sharp_corner_angle", sharp_corner_angle, ValueKind::Angle),
                    ("tolerance", tolerance, Length),
                    ("flat_stepover", flat_stepover, Length),
                    ("step_down", &op.depths.step_down, Length),
                ] {
                    if let Some(v) = self.cam_value(given, kind)? {
                        value[key] = json!(v);
                    }
                }
                let vcarve: engine::ops::VCarveOp = read(value, &extra)?;
                let carved = engine::ops::vcarve(&vcarve, &engine_tool)
                    .map_err(|e| placed_refusal(e, Some(&sf.frame)))?;
                notes.extend(carved.notes);
                let lowest = carved.toolpath.bounds().map(|(low, _)| low[2]);
                if lowest.is_some_and(|z| z <= sf.stock_min[2] + 1e-6) {
                    notes.push(
                        "The V-Carve goes through the stock: set a Flat Depth that ends over the stock's bottom."
                            .to_owned(),
                    );
                }
                carved.toolpath
            }
            // Inlay (mitcad#8015): the pocket or the piece, the outlines as
            // a V-Carve's; with straight walls an end mill's pockets, after
            // clearance tools only what they left.
            OperationKind::Inlay {
                half,
                walls,
                sharp_corner_angle,
                tolerance,
                flat_stepover,
                preserve_order,
                ..
            } => {
                if !on_mill {
                    return Err("An Inlay is cut on a mill.".to_owned());
                }
                let shape = self.cam_carve_shape(op, sf, tool, &outlines)?;
                notes.extend(shape.notes);
                let path = if *walls == crate::cam::InlayWallKind::Straight {
                    let earlier = v_carve::clearances_before(setup, op.id, op.id);
                    clearance_stock = if earlier.is_empty() {
                        None
                    } else {
                        Some(self.cam_clearance_stock(
                            setup,
                            sf,
                            machine,
                            &earlier,
                            tool.diameter,
                            done,
                        )?)
                    };
                    let depth = shape.start_depth.unwrap_or(0.0) + shape.flat_depth.unwrap_or(0.0);
                    let mut value = json!({"areas": shape.areas, "depth": depth,
                                           "step_down": step_down, "direction": op.direction,
                                           "heights": heights, "cutting": cutting});
                    if let Some(s) = stepover {
                        value["stepover"] = json!(s);
                    }
                    run::<engine::ops::InlayStraightOp>(value, &extra, |o| {
                        engine::ops::inlay_straight(o, &engine_tool, clearance_stock.as_ref())
                    })?
                } else {
                    let step = self.cam_value(&op.depths.step_down, Length)?;
                    if step.is_none() && *half == crate::cam::InlayHalf::Piece {
                        return Err(
                            "An inlay piece is cut from solid material: set its Maximum Stepdown."
                                .to_owned(),
                        );
                    }
                    let mut value = json!({"areas": shape.areas, "direction": op.direction,
                                           "heights": heights, "cutting": cutting,
                                           "preserve_order": preserve_order,
                                           "start_depth": shape.start_depth,
                                           "flat_depth": shape.flat_depth,
                                           "inlay": shape.inlay, "step_down": step,
                                           "sharp_corner_angle":
                                               engine::ops::inlay::DEFAULT_SHARP_CORNER_ANGLE,
                                           "cleared_by":
                                               self.cam_v_carve_cleared_by(setup, Some(machine), op)});
                    for (key, given, kind) in [
                        ("sharp_corner_angle", sharp_corner_angle, ValueKind::Angle),
                        ("tolerance", tolerance, Length),
                        ("flat_stepover", flat_stepover, Length),
                    ] {
                        if let Some(v) = self.cam_value(given, kind)? {
                            value[key] = json!(v);
                        }
                    }
                    let carved = engine::ops::vcarve(
                        &read::<engine::ops::VCarveOp>(value, &extra)?,
                        &engine_tool,
                    )
                    .map_err(|e| placed_refusal(e, Some(&sf.frame)))?;
                    notes.extend(carved.notes);
                    carved.toolpath
                };
                let lowest = path.bounds().map(|(low, _)| low[2]);
                if lowest.is_some_and(|z| z <= sf.stock_min[2] + 1e-6) {
                    notes.push(
                        "The Inlay goes through the stock: use a thicker stock, or a smaller Pocket Depth."
                            .to_owned(),
                    );
                }
                path
            }
            OperationKind::Trace {
                sideways,
                one_way,
                repeat,
                preserve_order,
                ..
            } => {
                if !on_mill {
                    return Err("A Trace is cut on a mill.".to_owned());
                }
                if matches!(tool.shape, crate::cam::ToolKind::Countersink { .. }) {
                    return Err(
                        "A trace needs an end mill, an engraving cutter or a chamfer mill: a countersink does not cut along a line."
                            .to_owned(),
                    );
                }
                if outlines.contours.is_empty() {
                    return Err(trace::NO_LINES.to_owned());
                }
                let values = self.cam_trace_values(op, &engine_tool)?;
                let bottoms = Self::cam_trace_bottoms(&values, &outlines, sf);
                if bottoms.iter().all(|b| *b >= top - 1e-9) {
                    return Err(
                        "The trace cuts nothing: its lines lie at its Top or over it. Give an Axial Offset below 0, a Line Width or a Bottom."
                            .to_owned(),
                    );
                }
                notes.extend(Self::cam_trace_notes(
                    op,
                    &outlines,
                    &bottoms,
                    top,
                    &engine_tool,
                ));
                // With no part to check the cut against, one through the
                // stock is told here (else the check for gouges does).
                let typed = matches!(values.depth, trace::TraceDepth::Bottom(_));
                let foot = sf.stock_min[2] + 1e-6;
                if sf.model_box.is_none() && !typed && bottoms.iter().any(|b| *b <= foot) {
                    notes.push(
                        "The trace cuts through the stock. To cut into the stock's top from lines at its foot, give a Bottom."
                            .to_owned(),
                    );
                }
                let texts = &outlines.traced_texts;
                let lines: Vec<Value> = outlines
                    .contours
                    .iter()
                    .zip(&bottoms)
                    .enumerate()
                    .filter(|(_, (_, bottom))| **bottom < top - 1e-9)
                    .map(|(k, ((line, _), bottom))| {
                        let text = texts.iter().position(|t| t.lines.contains(&k));
                        json!({"line": line, "top": top, "bottom": bottom,
                               "text": text.map_or(0, |t| t + 1)})
                    })
                    .collect();
                // Beside a line the passes run one way too: back at the
                // retract height only where that is over all the stock.
                let over_stock = retract >= sf.stock_max[2] + RETRACT_ABOVE_TOP / 2.0;
                let beside = *sideways != crate::cam::Sideways::Off;
                let one_way = *one_way || (beside && !over_stock);
                let mut value = json!({"lines": lines, "sideways": sideways,
                                       "step_down": step_down, "heights": heights,
                                       "cutting": cutting, "one_way": one_way,
                                       "repeat": repeat, "preserve_order": preserve_order,
                                       "order_by_depth": op.order_by_depth});
                // From letter to letter at the retract height, where that
                // is over all the stock.
                let letters = texts.iter().map(|t| t.height).reduce(f64::min);
                if let Some(height) = letters
                    && over_stock
                {
                    value["hop"] = json!({"height": retract, "within": 2.0 * height});
                }
                // Where the fixtures leave room, as a drilling's (none
                // where that cannot be told).
                let hops = if value.get("hop").is_some() && !setup.fixtures.is_empty() {
                    let check =
                        self.cam_drill_hops(setup, sf, machine, op, tool.number, &engine_tool);
                    if check.is_err()
                        && let Some(value) = value.as_object_mut()
                    {
                        value.remove("hop");
                    }
                    check.ok()
                } else {
                    None
                };
                let fades = self.cam_trace_fades(op)?;
                if !fades.is_none() {
                    value["fades"] = json!(fades);
                }
                let mut faded = None;
                let path =
                    run_placed::<engine::ops::TraceOp>(value, &extra, Some(&sf.frame), |o| {
                        let (path, told) = engine::ops::trace_told(o, &engine_tool, hops.as_ref())?;
                        faded = Some(told);
                        Ok(path)
                    })?;
                notes.extend(faded.iter().flat_map(trace::fade_notes));
                path
            }
            OperationKind::Texture { .. } => {
                if !on_mill {
                    return Err("A Texture is cut on a mill.".to_owned());
                }
                let on = texture::TextureOn {
                    setup,
                    sf,
                    machine,
                    stock: rest_stock.as_ref(),
                    outlines: &outlines,
                    top,
                    step_down,
                    heights: &heights,
                    cutting: &cutting,
                };
                let (path, told) = self.cam_texture(&on, op, tool, &engine_tool)?;
                notes.extend(told);
                path
            }
            // V-Carve Clearance (VC4, mitcad#5834): an end mill clearing
            // its V-Carve's flat floors before the V-bit, from its areas,
            // Start Depth and Flat Depth; the first pockets them, a later
            // one cuts only what the ones before it left.
            OperationKind::VCarveClearance { .. } => {
                if !on_mill {
                    return Err("A V-Carve Clearance is cut on a mill.".to_owned());
                }
                let carve = v_carve::v_carve_of(&self.state().cam, setup, op)?;
                let v_tool = machine.tools.get(carve.tool).ok_or_else(|| {
                    "The V-Carve's tool is not in the machine's tool library.".to_owned()
                })?;
                if matches!(v_tool.shape, crate::cam::ToolKind::Countersink { .. }) {
                    return Err(
                        "A V-Carve needs an engraving cutter or a chamfer mill (a V-bit)."
                            .to_owned(),
                    );
                }
                let v_bit = v_tool.engine()?;
                let earlier = v_carve::clearances_before(setup, carve.id, op.id);
                if earlier.iter().any(|e| {
                    machine
                        .tools
                        .get(e.tool)
                        .is_some_and(|t| t.diameter < tool.diameter - 1e-9)
                }) {
                    return Err(
                        "A V-Carve's clearance tools run largest first: move this one above the smaller tool's clearance."
                            .to_owned(),
                    );
                }
                // Its V-Carve's or Inlay's areas and depths, and what an
                // inlay refuses its clearances refuse too (mitcad#8015).
                let shape =
                    self.cam_carve_shape(carve, sf, v_tool, &self.cam_outlines(carve, sf)?)?;
                // A later one cuts what the earlier ones leave.
                clearance_stock = if earlier.is_empty() {
                    None
                } else {
                    Some(self.cam_clearance_stock(
                        setup,
                        sf,
                        machine,
                        &earlier,
                        tool.diameter,
                        done,
                    )?)
                };
                let mut value = json!({"areas": shape.areas, "v_bit": v_bit,
                                       "allowance": stock_to_leave, "step_down": step_down,
                                       "direction": op.direction, "heights": heights,
                                       "cutting": cutting});
                if let Some(s) = stepover {
                    value["stepover"] = json!(s);
                }
                for (key, depth) in [
                    ("start_depth", shape.start_depth),
                    ("flat_depth", shape.flat_depth),
                ] {
                    if let Some(v) = depth {
                        value[key] = json!(v);
                    }
                }
                if let Some(fit) = shape.inlay {
                    value["inlay"] = json!(fit);
                }
                run::<engine::ops::VCarveClearOp>(value, &extra, |o| {
                    engine::ops::vcarve_clearance(o, &engine_tool, clearance_stock.as_ref())
                })?
            }
            OperationKind::TurnFace
            | OperationKind::TurnRough { .. }
            | OperationKind::TurnFinish { .. }
            | OperationKind::TurnGroove { .. }
            | OperationKind::TurnPartOff { .. }
            | OperationKind::TurnDrill { .. }
            | OperationKind::TurnThread { .. } => {
                return Err("Turning operations need a lathe as the setup's machine.".to_owned());
            }
            // The bodies' sharp edges broken.
            OperationKind::Deburr { .. } => {
                if !on_mill {
                    return Err("A Deburr is cut on a mill.".to_owned());
                }
                let on = deburr::DeburrSetup {
                    setup,
                    sf,
                    machine,
                    done,
                };
                let (path, told) =
                    self.cam_deburr(&on, op, &engine_tool, &heights, &cutting, bottom_given)?;
                notes.extend(told);
                path
            }
            // A thread round the picked holes or bosses.
            OperationKind::ThreadMill { .. } => {
                let made = self.cam_thread_mill_path(
                    setup,
                    sf,
                    machine,
                    op,
                    tool,
                    top,
                    (&heights, &cutting),
                    done,
                    &mut notes,
                )?;
                // The spindle turns the way the cutter cuts.
                spindle = if made.left_cut {
                    SpindleDirection::Ccw
                } else {
                    SpindleDirection::Cw
                };
                engine_tool = made.tool;
                made.path
            }
            // Round holes down a helix, each to its own bottom when Bottom
            // is empty (mitcad#6014).
            OperationKind::HelicalBore { finish, .. } => {
                let holes = self.cam_bore_holes(setup, sf, op, bottom_given)?;
                resolved_bottom = bore::shared_bore_bottom(&holes);
                let holes = holes
                    .into_iter()
                    .map(|(mut hole, _)| {
                        hole.bottom = floor(hole.bottom)?;
                        Ok(hole)
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                let (pitch, angle) = self.cam_bore_descent(op, tool)?;
                let finish = match finish {
                    Some(f) => json!({"stock": self.cam_value(&f.stock, Length)?,
                                      "feed": self.cam_value(&f.feed, Length)?}),
                    None => Value::Null,
                };
                run_placed::<engine::ops::HelicalBoreOp>(
                    json!({"holes": holes, "top": top, "heights": heights, "cutting": cutting,
                           "pitch": pitch, "angle": angle, "stepover": stepover,
                           "direction": op.direction, "stock_to_leave": stock_to_leave,
                           "finish": finish}),
                    &extra,
                    Some(&sf.frame),
                    |o| engine::ops::helical_bore(o, &engine_tool),
                )?
            }
        };
        // Told where a ramp or a helix found no room: every operation that
        // takes the entry on a cut that may be too short for it (a Trace's
        // ramp takes half its line at the least where it does not fade; Ramp Down the Contour takes
        // no entry; Adaptive Clearing's helix has a note of its own).
        let enters = match &op.kind {
            OperationKind::Contour { .. } => op.contour_ramp.is_none(),
            OperationKind::Pocket
            | OperationKind::Rest { .. }
            | OperationKind::Roughing3d { .. }
            | OperationKind::VCarveClearance { .. }
            | OperationKind::Inlay {
                walls: crate::cam::InlayWallKind::Straight,
                ..
            } => true,
            OperationKind::Adaptive { .. } => matches!(op.entry, Some(Entry::Ramp { .. })),
            // Its other end's fade may leave the ramp no room.
            OperationKind::Trace {
                fade_in, fade_out, ..
            } => fade_in.is_some() || fade_out.is_some(),
            _ => false,
        };
        if enters && matches!(op.entry, Some(Entry::Ramp { .. } | Entry::Helix { .. })) {
            let left = rest_stock.as_ref().or(clearance_stock.as_ref());
            // No material there: beside the stock or over it, in a hole
            // drilled for it, or where the tools before cut.
            let air = |p: [f64; 3]| {
                let at = [p[0], p[1]];
                (flat
                    && ((0..2).any(|k| at[k] < sf.stock_min[k] || at[k] > sf.stock_max[k])
                        || p[2] >= sf.stock_max[2]))
                    || drilled
                        .iter()
                        .any(|(q, _)| (q[0] - at[0]).hypot(q[1] - at[1]) < 1e-6)
                    || left.is_some_and(|stock| {
                        stock
                            .height_at(at[0], at[1])
                            .is_none_or(|h| h <= p[2] + engine::ops::REST_TOLERANCE)
                    })
                    || bigger_tool
                        .iter()
                        .any(|o| engine::ops::bigger_tool_cut(o, at))
            };
            notes.extend(too_short_to_ramp(
                &engine::ops::plunged(&toolpath, &engine_tool, &before, air),
                &sf.frame,
            ));
        }
        // A feed for going across is no feed for a lift, a tab's rise or the
        // way down onto floor already cut: those stay within the machine's
        // maximum Z feed. The plunge and ramp feeds, a drilling's and the
        // slopes a tool follows stay as they are, for the machine check.
        if let Some(most) = machine.machine.max_feed_z
            && !drilling
        {
            let adaptive = op.kind.adaptive_settings().is_some();
            let ramp = self.cam_ramp_feed(op, feed, plunge)?.unwrap_or(plunge);
            toolpath.hold_vertical(most, adaptive, &[plunge, ramp]);
        }
        Ok(MilledOperation {
            program: ProgramOp {
                copy: None,
                name: op.name.clone(),
                tool: engine_tool,
                spindle_rpm: rpm,
                spindle,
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

    fn cam_fingerprint(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        machine: Option<&CamMachine>,
        op: &CamOperation,
    ) -> u128 {
        self.cam_fingerprint_known(
            setup,
            sf,
            machine,
            op,
            &|body| self.body_version(body),
            &mut Prints::default(),
        )
    }

    fn cam_state(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        fingerprint: u128,
    ) -> &'static str {
        let now = state(op, fingerprint);
        // Generated when the fingerprint had the patterns whole: up to date
        // while it still finds the same.
        if now == "out_of_date" && !setup.patterns.is_empty() && setup.patterns_are_plain() {
            let mut whole = Prints {
                whole_patterns: true,
                ..Prints::default()
            };
            let version = |body| self.body_version(body);
            let then = self.cam_fingerprint_known(setup, sf, machine, op, &version, &mut whole);
            return state(op, then);
        }
        now
    }

    fn cam_fingerprint_known(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        version: &dyn Fn(BodyUid) -> Option<u128>,
        known: &mut Prints,
    ) -> u128 {
        if let Some(fingerprint) = known.found.get(&op.id) {
            return *fingerprint;
        }
        let fingerprint = self.cam_fingerprint_afresh(setup, sf, machine, op, version, known);
        known.found.insert(op.id, fingerprint);
        fingerprint
    }

    fn cam_fingerprint_afresh(
        &self,
        setup: &CamSetup,
        sf: &Result<SetupFrame, String>,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        version: &dyn Fn(BodyUid) -> Option<u128>,
        known: &mut Prints,
    ) -> u128 {
        // A drilling's Hole Selection (H1b): the holes it finds now are
        // its inputs (a refusal: the rule as it is, computed again).
        let expanded = sf
            .as_ref()
            .ok()
            .and_then(|sf| self.cam_op_with_holes(setup, sf, op).ok());
        let op = expanded.as_deref().unwrap_or(op);
        let mut f = Fingerprint::new("mitcad-cam-operation");
        // A Contour's Width and Height of Cut are for the calculator only: no
        // toolpath depends on it (nor on its value, below).
        let mut without_width = op.clone();
        if let OperationKind::Contour {
            width_of_cut,
            height_of_cut,
            ..
        } = &mut without_width.kind
        {
            *width_of_cut = None;
            *height_of_cut = None;
        }
        let mut op_def = without_width.clone();
        op_def.generated = None;
        op_def.threads_told = false;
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
        // Not the stock's material but the speeds it gives count
        // (mitcad#7215, below): here the word of before stands where it
        // always stood, so that an older design's toolpaths stay up to date.
        setup_def.stock_material = Self::word_before(setup).map(StockMaterial::Word);
        setup_def.cut_as = None;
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
        // Where its patterns' copies are is the program's: of it, an
        // operation follows only what `cam_copies_fingerprint` says.
        let apart = !known.whole_patterns && !setup_def.patterns.is_empty();
        if apart {
            for pattern in &mut setup_def.patterns {
                pattern.leave_places();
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
        if apart {
            self.cam_copies_fingerprint(setup, sf, op, &mut f);
        }
        let tool = machine.and_then(|m| m.tools.get(op.tool));
        // The table is only drawn (FX1): no toolpath depends on it.
        let bare = machine.map(|m| crate::cam::engine::machine::Machine {
            table: None,
            ..m.machine.clone()
        });
        // Its rows for the design's own materials count by the speeds taken
        // from them.
        let hashed = tool.map(|t| CamTool {
            design_cutting_data: Vec::new(),
            ..t.clone()
        });
        let _ = serde_json::to_writer(&mut f, &(bare.as_ref(), hashed.as_ref()));
        // The speeds and the step down the stock's material gives, when they
        // are others than an operation of before took.
        if let Some(speeds) = self.cam_speeds_changed(setup, machine, op, tool) {
            f.str("speeds");
            let _ = serde_json::to_writer(&mut f, &speeds);
        }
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
                f.option(version(b.body), |f, v| {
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
        // Adaptive clearing goes other ways since it is walked, from outside
        // the stock and over a face's holes: one generated before that is out
        // of date, to be looked at again.
        if op.kind.adaptive_settings().is_some() {
            f.str("walk");
        }
        // So does a Pocket over a picked face's holes (mitcad#7120): one
        // generated while it went round them is out of date, so that no
        // program goes over a clamping screw without the note.
        if stock_contours::pocket_over_holes(op) {
            f.str("holes");
        }
        // A shank wider than the cutter is kept off the part: one generated
        // before that is out of date.
        if (op.kind.machines_surfaces() || matches!(op.kind, OperationKind::Deburr { .. }))
            && tool.is_some_and(|t| t.shank_diameter.is_some_and(|d| d > t.diameter))
        {
            f.str("shank");
        }
        // The surfaces are meshed to the bodies' own (mitcad#6938): one
        // generated on the coarser mesh is out of date, as its path changes.
        // So does one that starts from a stock body.
        if op.kind.machines_surfaces()
            || matches!(op.kind, OperationKind::Deburr { .. })
            || (op.kind.follows_stock() && matches!(setup.stock, Stock::Body { .. }))
        {
            f.str("measured");
        }
        // A V-Carve follows the clearance tools before it (mitcad#5834):
        // their tools' radii and Allowances in order (none: nothing
        // written, as before).
        if let OperationKind::VCarve { .. } | OperationKind::Inlay { .. } = op.kind {
            let cleared_by = self.cam_v_carve_cleared_by(setup, machine, op);
            if !cleared_by.is_empty() {
                let _ = serde_json::to_writer(&mut f, &cleared_by);
            }
        }
        // A V-Carve Clearance follows its V-Carve (its areas, depths and
        // V-bit: its own fingerprint, which takes the clearances' tools
        // and Allowances but not their fingerprints), the clearances
        // before it (their fingerprints) and the stock body they cut.
        let clears = matches!(op.kind, OperationKind::VCarveClearance { .. })
            .then(|| v_carve::v_carve_of(&self.state().cam, setup, op));
        // So does an Inlay with straight walls, which cuts what its
        // clearances left (mitcad#8015): not by their fingerprints, which
        // take its own.
        let straight = matches!(
            op.kind,
            OperationKind::Inlay {
                walls: crate::cam::InlayWallKind::Straight,
                ..
            }
        );
        if straight {
            let read = self.cam_clearances_read(setup, machine, op);
            let _ = serde_json::to_writer(&mut f, &read);
        }
        if clears.is_some() || straight {
            match clears {
                Some(Ok(carve)) => {
                    f.u128(u128::from(carve.id));
                    f.u128(self.cam_fingerprint_known(setup, sf, machine, carve, version, known));
                    for earlier in v_carve::clearances_before(setup, carve.id, op.id) {
                        f.u128(u128::from(earlier.id));
                        f.u128(
                            self.cam_fingerprint_known(setup, sf, machine, earlier, version, known),
                        );
                    }
                }
                Some(Err(e)) => {
                    f.str(&e);
                }
                None => {}
            }
            if let Stock::Body { body, occurrence } = &setup.stock {
                f.option(version(*body), |f, v| {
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
        // A drilling with a tool that can't cut from solid (a tap, a reamer,
        // a boring head) is checked against what the earlier operations of
        // its setup cut (H3): their fingerprints in order, as below. Only
        // those: other drillings' fingerprints are as they were.
        // So is one whose Top and Retract Height are Auto: it starts
        // where they cut the stock down (answer 6b).
        if earlier::drills_what_is_cut(op, tool) {
            for earlier in earlier::operations_before(setup, op) {
                f.u128(u128::from(earlier.id));
                f.u128(self.cam_fingerprint_known(setup, sf, machine, earlier, version, known));
            }
        }
        // A rest machining from earlier operations follows what they cut
        // (mitcad#2821): their own fingerprints in order (editing, moving,
        // suppressing or deleting one changes it, as does a source it
        // cannot follow) and the stock body they cut.
        if op.kind.follows_stock() {
            match rest_upstream(&self.state().cam, setup, op) {
                Ok(upstream) => {
                    for earlier in upstream.into_iter().flatten() {
                        f.u128(u128::from(earlier.id));
                        f.u128(
                            self.cam_fingerprint_known(setup, sf, machine, earlier, version, known),
                        );
                        // At every copy of a pattern of its own.
                        let places = sf
                            .as_ref()
                            .ok()
                            .and_then(|sf| self.cam_places_before(setup, sf, op, earlier));
                        match places {
                            Some(Ok(places)) if places.iter().any(CopyPlace::turns) => {
                                let _ = serde_json::to_writer(&mut f, &places);
                            }
                            // Only moved: their shifts, as before any turned.
                            Some(places) => {
                                let shifts = places
                                    .map(|p| p.iter().map(|p| p.shift).collect::<Vec<[f64; 2]>>());
                                let _ = serde_json::to_writer(&mut f, &shifts);
                            }
                            None => {}
                        }
                    }
                }
                Err(e) => {
                    f.str(&e);
                }
            }
            if let Stock::Body { body, occurrence } = &setup.stock {
                f.option(version(*body), |f, v| {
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
        // A Slot Feedrate follows the shape of a stock body (mitcad#8014);
        // its box is the setup's, below. So do a Texture's ways, and its area
        // when it has no picks.
        let textured = matches!(op.kind, OperationKind::Texture { .. });
        if (op.slot_feedrate.is_some() || textured)
            && let Stock::Body { body, occurrence } = &setup.stock
        {
            f.option(version(*body), |f, v| {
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
        // A finish into undercuts follows the roughings of its side before
        // it on its spindle (mitcad#2549): what they leave decides whether
        // an undercut deeper than its insert cuts is refused. Their own
        // fingerprints (the roughing, its tool, its allowances and the
        // part), in order; suppressing, moving or editing one changes it.
        for earlier in earlier::undercut_roughings(setup, op) {
            f.u128(self.cam_fingerprint_known(setup, sf, machine, earlier, version, known));
        }
        // A boring starts in the hole the Turn Drills before it on its
        // spindle left: their own fingerprints, in order.
        for earlier in earlier::bored_drillings(setup, op) {
            f.u128(self.cam_fingerprint_known(setup, sf, machine, earlier, version, known));
        }
        self.cam_deburr_fingerprint(setup, machine, op, &mut f, version);
        // A Deburr tells of stock the operations before it left on its edges;
        // one from below goes down through what they cut open, at a pattern's
        // other copies only through what its own cut.
        if matches!(op.kind, OperationKind::Deburr { .. }) {
            if tool.is_some_and(|t| t.cuts_from_below())
                && let Some(pattern) = setup.copied_with(op.id)
            {
                f.str(&pattern.name);
                for id in &pattern.operations {
                    f.u128(u128::from(*id));
                }
            }
            for earlier in earlier::operations_before(setup, op) {
                f.u128(u128::from(earlier.id));
                f.u128(self.cam_fingerprint_known(setup, sf, machine, earlier, version, known));
            }
        }
        // A Trace hops from letter to letter where the fixtures leave room
        // for the tool and its holder; a Texture's strokes keep clear of them
        // too, and its holder of the bodies.
        let hops = matches!(op.kind, OperationKind::Trace { .. }) && !setup.fixtures.is_empty();
        if hops || textured {
            self.cam_fixtures_fingerprint(setup, &mut f, version);
            if let (Some(m), Some(t)) = (machine, tool) {
                let _ = serde_json::to_writer(&mut f, &self.cam_spindle_model(m, t.number));
            }
        }
        // The setup's bodies, their versions and placements, when the
        // toolpath is made from them.
        let on_lathe = machine.is_some_and(|m| m.machine.lathe.is_some());
        if bodies_read::reads_setup_bodies(op, on_lathe) {
            let bodies = match op.kind {
                OperationKind::Deburr { .. } => self.cam_deburr_bodies(setup),
                _ => self.cam_setup_bodies(setup),
            };
            match bodies {
                Ok(bodies) => {
                    for (body, placement) in bodies {
                        f.option(version(body), |f, v| {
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
                // Only when set: the fingerprints without it as before.
                if let Some(c) = sf.clamp_z {
                    f.str("clamp").f64(c);
                }
                if let Some(axis) = sf.bar {
                    f.str("bar").u128(axis.index() as u128);
                }
            }
            Err(e) => {
                f.str(e);
            }
        }
        for (value, kind) in setup_values
            .values()
            .into_iter()
            .chain(without_width.values())
        {
            match value.evaluate(params, kind) {
                Ok(v) => f.f64(v),
                Err(e) => f.str(&e),
            };
        }
        // (Its picked points too: a moved one moves where the tool starts.)
        let points = op.entry_positions.iter().chain(&op.predrill_positions);
        for input in op.inputs.iter().chain(points) {
            let (body, sketch) = input.source();
            if let Some(body) = body {
                f.option(version(body), |f, v| {
                    f.u128(v);
                });
            }
            if let Some(sketch) = sketch {
                let version = self.last_result().sketches.get(&sketch).map(|s| s.version);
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
            if let CamInput::Point { at, occurrence, .. } = input {
                // A blind wall can change depth without moving its axis.
                if op.auto_bottom_from_selection
                    && op.depths.bottom.is_none()
                    && matches!(op.kind, OperationKind::Drill { .. })
                    && let GeomRef::Face { body, .. } = at
                {
                    f.option(version(*body), |f, v| {
                        f.u128(v);
                    });
                }
                // A Helical Bore is as wide as its picks (mitcad#6014), a
                // Thread Milling's thread as they are.
                if matches!(
                    op.kind,
                    OperationKind::HelicalBore { .. } | OperationKind::ThreadMill { .. }
                ) {
                    match at {
                        GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } => {
                            f.option(version(*body), |f, v| {
                                f.u128(v);
                            });
                        }
                        GeomRef::SketchCurves { sketch, .. } => {
                            let version =
                                self.last_result().sketches.get(sketch).map(|s| s.version);
                            f.option(version, |f, v| {
                                f.u128(v);
                            });
                        }
                        _ => {}
                    }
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
        // Where its tabs are placed (mitcad#6197): a vertex or a sketch
        // point picked may move with the design.
        for input in op
            .tabs
            .iter()
            .filter_map(|t| t.positions.as_ref())
            .flatten()
        {
            match self.cam_tab_position(input) {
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
        // Round Finishing follows its picked center (mitcad#6017).
        self.cam_round_fingerprint(op, sf.as_ref().ok(), &mut f);
        // A Thread Milling with the holes' own thread, where that is read
        // since mitcad#7221 and was not, or was another: one generated then
        // is out of date. (A changed thread changes its body's version.)
        if let Ok(sf) = sf {
            for thread in self.cam_threads_read_anew(setup, sf, op) {
                f.str("thread").str(&thread);
            }
        }
        f.finish()
    }

    fn compute_cam_setup(
        &self,
        index: usize,
        only: Option<&[u32]>,
    ) -> Result<SetupRun<'_>, ModelError> {
        let run = self.cam_setup_run(index, only);
        if self.monitor().is_some_and(|m| m.is_cancelled()) {
            return Err(ModelError::Cancelled);
        }
        Ok(run)
    }

    fn cam_setup_run(&self, index: usize, only: Option<&[u32]>) -> SetupRun<'_> {
        let setup = &self.state().cam.setups[index];
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        let frame = self.cam_setup_frame(setup);
        // In order: a rest machining from earlier operations takes their
        // toolpaths as computed here (mitcad#2821).
        let mut operations: Vec<Computed> = Vec::new();
        // Toolpaths already computed ([`CamComputed`]).
        let kept = self.side_cache::<CamComputed>();
        let mut known = Prints::default();
        let is_asked = |op: &&CamOperation| only.is_none_or(|ids| ids.contains(&op.id));
        // How many, for the progress shown.
        let asked = setup.operations.iter().filter(is_asked).count();
        for op in setup.operations.iter().filter(is_asked) {
            // (Its fingerprint finds a Hole Selection's holes itself.)
            let fingerprint = self.cam_fingerprint_known(
                setup,
                &frame,
                machine,
                op,
                &|body| self.body_version(body),
                &mut known,
            );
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
            // Its pattern's picked direction or axis is gone: it waits for
            // it, as for a work zero that is gone.
            let refused = refused.or_else(|| {
                frame
                    .as_ref()
                    .ok()
                    .and_then(|sf| self.cam_waits_for_pattern(setup, op.id, sf))
            });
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
                        if let Some(monitor) = self.monitor() {
                            // (Whoever asked for the setup sees to a cancel.)
                            let _ = monitor.enter(operations.len(), asked);
                            monitor.evaluating(&op.name);
                        }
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
                // The round bar in the stock's box (GitHub #2061).
                if let Some(bar) = sf.round_bar() {
                    out["stock_bar"] = json!({
                        "axis": sf.bar,
                        "diameter": 2.0 * bar.radius(),
                        "length": bar.length(),
                    });
                }
                out
            }
            Err(e) => json!({"error": e}),
        }
    }

    // Commands.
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
            if self.cam_axis(y).is_none() {
                return Err(invalid(
                    "The work Y cannot be found: pick a straight edge or an axis.",
                ));
            }
        }
        if let Some(z) = &setup.wcs.z {
            self.cam_placement(self.cam_ref_owner(z), &setup.wcs.z_occurrence)
                .map_err(invalid)?;
            if self.resolve_plane(z).is_err() && self.cam_axis(z).is_none() {
                return Err(invalid(
                    "The work Z cannot be found: pick a planar face, a plane or an axis.",
                ));
            }
        }
        if let Some(x) = &setup.wcs.x {
            self.cam_placement(self.cam_ref_owner(x), &setup.wcs.x_occurrence)
                .map_err(invalid)?;
            if self.cam_axis(x).is_none() {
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
                // A suppressed one whose pick is gone may stay so.
                if pattern.suppressed && self.cam_pattern_places(setup, pattern, None).is_err() {
                    continue;
                }
                self.cam_engine_pattern(setup, pattern, None)
                    .and_then(|p| p.validate().map_err(|e| e.message))
                    .map_err(|e| invalid(format!("{}: {e}", pattern.name)))?;
            }
        }
        // (After the patterns, whose refusal names the pattern.)
        for (value, kind) in setup.values() {
            value.evaluate(self.parameters(), kind).map_err(invalid)?;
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

    fn check_cam_operation(
        &self,
        cam: &CamState,
        setup: &CamSetup,
        op: &CamOperation,
    ) -> Result<(), ModelError> {
        check_operation(op).map_err(invalid)?;
        // Hole Selection finds a mill setup's holes (H1b).
        if op.kind.hole_selection().is_some() && self.cam_on_lathe(setup) {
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
                if let OperationKind::TurnDrill { cycle, .. } = &op.kind {
                    tool.on_centre_engine().map_err(invalid)?;
                    let taps = matches!(tool.shape, ToolKind::Tap { .. });
                    match cycle {
                        Some(TurnDrillCycle::Tapping) if !taps => {
                            return Err(invalid(
                                "Tapping cuts with a tap: choose a tap as the tool.",
                            ));
                        }
                        Some(TurnDrillCycle::Drilling) if taps => {
                            return Err(invalid("A tap only taps: choose Tapping as the Cycle."));
                        }
                        _ => {}
                    }
                } else if op.kind.is_turning() && !tool.shape.is_turning() {
                    return Err(invalid(if mills {
                        format!(
                            "Tool {} is a live tool: turning needs a lathe tool.",
                            op.tool
                        )
                    } else {
                        format!(
                            "Tool {} cuts on center: this operation needs a lathe tool.",
                            op.tool
                        )
                    }));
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
        for input in op.inputs.iter().chain(&op.predrill_positions) {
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
            if let CamInput::Point { at, occurrence, .. } = input {
                self.cam_point(at, occurrence).map_err(invalid)?;
            }
        }
        for (value, kind) in op.values() {
            value.evaluate(self.parameters(), kind).map_err(invalid)?;
        }
        // A Round Finishing's center and the radius its stepover is
        // measured at (mitcad#6017).
        if let OperationKind::RoundFinish {
            center,
            stepover_radius,
            ..
        } = &op.kind
        {
            if let Some(CamInput::Point { at, occurrence, .. }) = center {
                self.cam_point(at, occurrence).map_err(invalid)?;
            }
            if let Some(radius) = stepover_radius {
                let mm = radius
                    .evaluate(self.parameters(), ValueKind::Length)
                    .map_err(invalid)?;
                if !(mm.is_finite() && mm > 0.0) {
                    return Err(invalid("The Stepover Radius must be more than 0."));
                }
            }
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
        // Adaptive Clearing's Rest Machining works from what was cut.
        if matches!(
            op.kind,
            OperationKind::Adaptive {
                rest: Some(RestSource::BiggerTool),
                ..
            } | OperationKind::Roughing3d {
                rest: Some(RestSource::BiggerTool),
                ..
            }
        ) {
            return Err(invalid(
                "Adaptive Clearing's Rest Machining follows the previous operations or a chosen one.",
            ));
        }
        // Adaptive clearing's maximum engagement (mitcad#2824) or its
        // Optimal Load, as its generation takes them.
        if let OperationKind::Roughing3d {
            fine_step_down: Some(fine),
            ..
        } = &op.kind
        {
            let mm = fine
                .evaluate(self.parameters(), ValueKind::Length)
                .map_err(invalid)?;
            if !(mm.is_finite() && mm > 0.0) {
                return Err(invalid("The Fine Stepdown must be more than 0."));
            }
        }
        if let Some(AdaptiveSettings {
            max_engagement,
            optimal_load,
            min_cutting_radius,
            no_engagement_feed,
            lift_height,
            min_ramp_diameter,
            max_ramp_stepdown,
            ramp_clearance,
            ..
        }) = &op.kind.adaptive_settings()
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
                    | OperationKind::HorizontalFinish
                    | OperationKind::RouterEdge { .. }
                    | OperationKind::VCarve { .. }
                    | OperationKind::Inlay {
                        walls: crate::cam::InlayWallKind::Sloping,
                        ..
                    }
                    | OperationKind::HelicalBore { .. }
                    | OperationKind::ThreadMill { .. }
                    | OperationKind::Deburr { .. }
                    | OperationKind::RoundFinish { .. }
                    | OperationKind::SlopeFinish { .. }
                    | OperationKind::Texture { .. }
            )
        {
            return Err(invalid(
                "Ramp and helix entries are for contours and the clearing operations.",
            ));
        }
        if let OperationKind::Deburr { passes, .. } = &op.kind {
            if passes.is_some_and(|n| n == 0 || n > 100) {
                return Err(invalid("A Deburr's Number of Passes is 1 to 100."));
            }
            if op.stock_to_leave.is_some() || op.stepover.is_some() || op.depths.step_down.is_some()
            {
                return Err(invalid(
                    "A Deburr has no Step Down, Stepover or Stock to Leave: its Break Width says how much it takes off.",
                ));
            }
            if self.cam_on_lathe(setup) {
                return Err(invalid("A Deburr is cut on a mill."));
            }
        }
        if let OperationKind::Trace {
            line_width, repeat, ..
        } = &op.kind
        {
            if matches!(op.entry, Some(Entry::Helix { .. })) {
                return Err(invalid(
                    "A Trace has no room for a helix: go down by a ramp or a plunge.",
                ));
            }
            if *repeat > engine::ops::trace::MAX_REPEAT {
                return Err(invalid("Repeat Passes is at most 20."));
            }
            if line_width.is_some() && op.depths.bottom.is_some() {
                return Err(invalid(
                    "A Trace's Line Width sets how deep it goes: leave Bottom empty, or the Line Width.",
                ));
            }
            self.cam_trace_fades(op).map_err(invalid)?;
            if op.stock_to_leave.is_some() || op.stepover.is_some() {
                return Err(invalid(
                    "A Trace has no Stepover or Stock to Leave: it runs along its lines.",
                ));
            }
            if self.cam_on_lathe(setup) {
                return Err(invalid("A Trace is cut on a mill."));
            }
        }
        if let OperationKind::ThreadMill {
            starts,
            passes,
            spring_passes,
            ..
        } = &op.kind
        {
            let most = engine::ops::thread_mill::MAX_THREAD_PASSES;
            if starts.is_some_and(|s| !(1..=20).contains(&s)) {
                return Err(invalid("A thread has 1 to 20 starts."));
            }
            if passes.is_some_and(|p| !(1..=most).contains(&p)) {
                return Err(invalid("The Number of Passes is from 1 to 50."));
            }
            if *spring_passes > most {
                return Err(invalid("The Spring Passes are at most 50."));
            }
            if op.depths.step_down.is_some() || op.stepover.is_some() {
                return Err(invalid(
                    "A Thread Milling has no Step Down or Stepover: its thread and Number of Passes set them.",
                ));
            }
            if self.cam_on_lathe(setup) {
                return Err(invalid(
                    "A Thread Milling is cut on a mill: a lathe turns its threads with Threading.",
                ));
            }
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
        if !op.predrill_positions.is_empty() {
            if !matches!(op.kind, OperationKind::Adaptive { .. }) {
                return Err(invalid("Predrill Positions are for Adaptive Clearing."));
            }
            if (op.predrill_positions.iter()).any(|i| !matches!(i, CamInput::Point { .. })) {
                return Err(invalid(PREDRILL_POINT));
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
        // A Helical Bore (mitcad#6014): its own values, and none of those it
        // does not use.
        if let OperationKind::HelicalBore {
            pitch,
            angle,
            finish,
            ..
        } = &op.kind
        {
            let value = |v: &Option<CamValue>, kind: ValueKind| {
                v.as_ref()
                    .map(|v| v.evaluate(self.parameters(), kind))
                    .transpose()
                    .map_err(invalid)
            };
            let more = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
            if !more(value(pitch, ValueKind::Length)?) {
                return Err(invalid("The Pitch must be more than 0."));
            }
            if value(angle, ValueKind::Angle)?
                .is_some_and(|a| !(a.is_finite() && a > 0.0 && a < 90.0))
            {
                return Err(invalid(
                    "The Ramping Angle must be more than 0 and less than 90 degrees.",
                ));
            }
            if let Some(f) = finish {
                if !more(value(&f.stock, ValueKind::Length)?) {
                    return Err(invalid("The Finishing Stock must be more than 0."));
                }
                if !more(value(&f.feed, ValueKind::Length)?) {
                    return Err(invalid("The Finish Feedrate must be more than 0."));
                }
            }
            if op.depths.step_down.is_some() {
                return Err(invalid(
                    "A Helical Bore has no Stepdown: its Pitch and Ramping Angle set how deep each turn goes.",
                ));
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
        // V-Carve (mitcad#5828): as deep as the outlines are wide, down to
        // its Flat Depth.
        if let OperationKind::VCarve {
            start_depth,
            flat_depth,
            sharp_corner_angle,
            tolerance,
            flat_stepover,
            ..
        } = &op.kind
        {
            let value = |v: &Option<CamValue>, kind: ValueKind| {
                v.as_ref()
                    .map(|v| v.evaluate(self.parameters(), kind))
                    .transpose()
                    .map_err(invalid)
            };
            let mm = |v: &Option<CamValue>| value(v, ValueKind::Length);
            if mm(start_depth)?.is_some_and(|d| !(d.is_finite() && d >= 0.0)) {
                return Err(invalid("The Start Depth must be 0 or more."));
            }
            if mm(flat_depth)?.is_some_and(|d| !(d.is_finite() && d > 0.0)) {
                return Err(invalid("The Flat Depth must be more than 0."));
            }
            if value(sharp_corner_angle, ValueKind::Angle)?
                .is_some_and(|a| !(a.is_finite() && a > 0.0 && a <= 180.0))
            {
                return Err(invalid(
                    "The Sharp Corner Angle must be more than 0 and at most 180 degrees.",
                ));
            }
            if let Some(why) = mm(tolerance)?.and_then(mitcad_cam::ops::vcarve::tolerance_refusal) {
                return Err(invalid(why));
            }
            if mm(flat_stepover)?.is_some_and(|s| !(s.is_finite() && s > 0.0)) {
                return Err(invalid("The Flat Stepover must be more than 0."));
            }
            if op.depths.bottom.is_some() || op.stock_to_leave.is_some() || op.stepover.is_some() {
                return Err(invalid(
                    "A V-Carve has no Bottom, Stepover or Stock to Leave: the outlines' width sets how deep it goes, down to its Flat Depth.",
                ));
            }
            if self.cam_on_lathe(setup) {
                return Err(invalid("A V-Carve is cut on a mill."));
            }
        }
        // An Inlay's lengths and what it does not take (mitcad#8015).
        if let OperationKind::Inlay { .. } = &op.kind {
            self.cam_check_inlay(op).map_err(invalid)?;
            if self.cam_on_lathe(setup) {
                return Err(invalid("An Inlay is cut on a mill."));
            }
        }
        if let OperationKind::Texture { .. } = &op.kind {
            self.cam_check_texture(op).map_err(invalid)?;
            if self.cam_on_lathe(setup) {
                return Err(invalid("A Texture is cut on a mill."));
            }
        }
        // V-Carve Clearance (VC4, mitcad#5834): its V-Carve's areas and
        // depths; its own tool, feeds, Stepover, Stock to Leave (the
        // Allowance), Step Down and entry.
        if let OperationKind::VCarveClearance { .. } = &op.kind {
            if !op.inputs.is_empty() {
                return Err(invalid(
                    "A V-Carve Clearance clears its V-Carve's areas: it has no picks of its own.",
                ));
            }
            if op.depths.top.is_some() || op.depths.bottom.is_some() {
                return Err(invalid(
                    "A V-Carve Clearance cuts from its V-Carve's Start Depth down to its Flat Depth: leave Top and Bottom empty.",
                ));
            }
            if self.cam_on_lathe(setup) {
                return Err(invalid("A V-Carve Clearance is cut on a mill."));
            }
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
        if op.slot_feedrate.is_some() {
            if !matches!(
                op.kind,
                OperationKind::Contour { .. } | OperationKind::Pocket
            ) {
                return Err(invalid("Slot Feedrate is for contours and pockets."));
            }
            let feed = self
                .cam_value(&op.slot_feedrate, ValueKind::Length)
                .map_err(invalid)?;
            if feed.is_some_and(|f| !(f.is_finite() && f > 0.0)) {
                return Err(invalid("The Slot Feedrate must be more than 0."));
            }
        }
        if op
            .finishing_passes
            .as_ref()
            .is_some_and(|p| !(1..=100).contains(&p.count))
        {
            return Err(invalid("An operation has 1 to 100 finishing passes."));
        }
        let depths = op.finishing_stepdowns.is_some() || op.order_by_depth;
        let traced = matches!(op.kind, OperationKind::Trace { .. });
        if depths
            && !(traced && op.finishing_stepdowns.is_none())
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
                OperationKind::Pocket
                    | OperationKind::Adaptive { .. }
                    | OperationKind::Roughing3d { adaptive: true, .. }
            )
        {
            return Err(invalid(
                "Stock Contours is for pockets and adaptive clearing.",
            ));
        }
        if (op.tool_containment.is_some() || op.boundary_offset.is_some())
            && (!op.kind.machines_surfaces() || op.kind == OperationKind::HorizontalFinish)
        {
            return Err(invalid(
                "Tool Containment is for the 3D operations with a Boundary.",
            ));
        }
        if op.axial_stock_to_leave.is_some()
            && !matches!(
                op.kind,
                OperationKind::Contour { .. }
                    | OperationKind::Pocket
                    | OperationKind::Adaptive { .. }
                    | OperationKind::Rest { .. }
                    | OperationKind::Roughing3d { .. }
                    | OperationKind::HorizontalFinish
                    | OperationKind::HelicalBore { .. }
            )
        {
            return Err(invalid(
                "Axial (floor) Stock to Leave is for contours, pockets, adaptive clearing, rest machining, 3D roughing, horizontal finishing and helical bores.",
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

    fn with_stock_choice(&self, mut input: CamSetupInput) -> Result<CamSetupInput, ModelError> {
        input.stock_material = match input.stock_material {
            Some(Some(given)) => Some(Some(self.given_stock(given)?)),
            none => none,
        };
        Ok(input)
    }

    fn cam_speeds_changed(
        &self,
        setup: &CamSetup,
        machine: Option<&CamMachine>,
        op: &CamOperation,
        tool: Option<&CamTool>,
    ) -> Option<Vec<Option<f64>>> {
        let tool = tool?;
        if op.kind.is_turning() {
            return None;
        }
        let now = self.stock_cut(setup);
        let before = Self::stock_cut_before(setup);
        let taken = |cut: &crate::cam::StockCut, speeds: Option<engine::tool::Cutting>| {
            let cutting = &op.cutting;
            let mut taken = vec![
                speeds
                    .filter(|_| cutting.spindle_rpm.is_none())
                    .map(|s| s.spindle_rpm),
                speeds.filter(|_| cutting.feed.is_none()).map(|s| s.feed),
                speeds
                    .filter(|_| cutting.plunge_feed.is_none())
                    .map(|s| s.plunge_feed),
            ];
            // How deep a pass of a Thread Milling goes in follows the
            // material too.
            if let OperationKind::ThreadMill { passes: None, .. } = &op.kind {
                taken.push(Some(thread_mill::pass_share(cut.group)));
            }
            taken
        };
        // The empty fields' values as the toolpath takes them now, against the
        // tool's own, which every design from before mitcad#8008 took: while
        // they are the same, its toolpath is too.
        let auto = machine.map(|m| self.cam_auto_cutting(setup, m, op, tool));
        let speeds = match &auto {
            Some(auto) => auto.speeds,
            None => tool.speeds_in(&now),
        };
        let mut now = taken(&now, speeds);
        let usual = default_step_down(&op.kind, tool).value;
        if op.depths.step_down.is_none()
            && let Some(step) = auto.as_ref().and_then(AutoCutting::step_down)
            && (step - usual).abs() > 1e-9
        {
            now.push(Some(step));
        }
        (now != taken(&before, tool.speeds_in(&before))).then_some(now)
    }

    fn new_cam_setup(cam: &CamState, id: u32) -> CamSetup {
        CamSetup {
            patterns: Vec::new(),
            id,
            name: format!("Setup {}", cam.setups.len() + 1),
            bodies: Vec::new(),
            fixtures: Vec::new(),
            stock: Stock::default(),
            stock_material: None,
            cut_as: None,
            wcs: Default::default(),
            work_offset: 1,
            safe_height: CamValue::Number(15.0),
            clamp_height: None,
            machine: (cam.machines.len() == 1).then(|| cam.machines[0].id.clone()),
            dialect: None,
            post: Default::default(),
            probe_work_zero: false,
            notes: String::new(),
            placement: None,
            visible: true,
            operations: Vec::new(),
            lathe: None,
            nest: None,
            manual_code: Vec::new(),
        }
    }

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
            cutting: crate::cam::CuttingInput {
                ramp_from_feed: true,
                ..Default::default()
            },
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
            predrill_positions: Vec::new(),
            tangential_extension: None,
            notes: String::new(),
            background: None,
            finishing_passes: None,
            finish_feedrate: None,
            slot_feedrate: None,
            feed_reduction: None,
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
            tool_containment: None,
            boundary_offset: None,
            flipped_outlines: Vec::new(),
            suppressed: false,
            visible: true,
            generated: None,
            threads_told: false,
            turning: None,
            live: None,
            plane: None,
            sub_spindle: false,
        }
    }

    fn cam_operation_index(&self, operation: u32) -> Result<(usize, usize), ModelError> {
        self.state()
            .cam
            .find_operation(operation)
            .ok_or_else(|| invalid("There is no such CAM operation."))
    }

    fn keep_cam_machine(&self, cam: &mut CamState, machine: CamMachine) -> Result<(), ModelError> {
        machine.check().map_err(invalid)?;
        let project = self.cam_project(None);
        // The holders of the user's own its tools name: the design keeps a
        // copy (TL6b), as for one tool.
        for tool in &machine.tools.tools {
            if let Some(holder) = tool.holder.as_deref() {
                part_holders::bring_cam_holder(cam, holder, project.as_deref());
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
        Ok(())
    }

    fn cam_machine_index(&self, id: &str) -> Result<usize, ModelError> {
        self.state()
            .cam
            .machines
            .iter()
            .position(|m| m.id == id)
            .ok_or_else(|| invalid("The design keeps no such machine."))
    }

    // Queries.
    fn cam_operation_json(
        &self,
        op: &CamOperation,
        fingerprint: u128,
        state: &'static str,
    ) -> Value {
        let mut value = serde_json::to_value(op).unwrap_or_else(|_| json!({}));
        // The outlines of a typed text's letters stay in the design: the
        // same text sent back in an edit keeps them (mitcad#6177).
        for input in value
            .get_mut("inputs")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(text) = input.get_mut("text").and_then(Value::as_object_mut) {
                text.remove("glyphs");
            }
        }
        if let Some(fields) = value.as_object_mut() {
            fields.remove("threads_told");
        }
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

    fn cam_setup_json(&self, index: usize) -> Value {
        let setup = &self.state().cam.setups[index];
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m));
        let frame = self.cam_setup_frame(setup);
        let mut known = Prints::default();
        let mut operations: Vec<Value> = setup
            .operations
            .iter()
            .map(|op| {
                let fingerprint = self.cam_fingerprint_known(
                    setup,
                    &frame,
                    machine,
                    op,
                    &|body| self.body_version(body),
                    &mut known,
                );
                let state = self.cam_state(setup, &frame, machine, op, fingerprint);
                let mut value = self.cam_operation_json(op, fingerprint, state);
                // A drill over its holes, for the Browser: also in a design
                // just opened (mitcad#7220).
                if let Some(warning) = self.cam_drill_oversize_kept(setup, op, fingerprint) {
                    value["warning"] = json!(warning);
                }
                value
            })
            .collect();
        // Each operation's tool by name, for the browser's tool row under
        // it: none when the machine has no such tool.
        if let Some(machine) = machine {
            for (op, value) in setup.operations.iter().zip(operations.iter_mut()) {
                if let Some(tool) = machine.tools.tools.iter().find(|t| t.number == op.tool) {
                    value["tool_name"] = json!(tool.name);
                }
            }
        }
        // Where its thread is not the model's, and what a Same Thread made
        // before finds now (mitcad#7221).
        for (op, value) in setup.operations.iter().zip(operations.iter_mut()) {
            if let Some(notice) = self.cam_thread_notice(setup, op) {
                value["thread_notice"] = notice;
            }
            if let Some(notice) = self.cam_holes_notice(setup, op) {
                value["holes_notice"] = notice;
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
        // The Stock Material (mitcad#7215): the choice, and the material it
        // means now with what the setup says of it. The word its toolpaths
        // were made by before stays inside.
        if let Some(choice) = self.stock_choice(setup) {
            value["stock_material"] = json!(choice);
        }
        value["stock_material_now"] = self.stock_material_json(setup);
        if let Some(fields) = value.as_object_mut() {
            fields.remove("cut_as");
        }
        if lathe {
            // A lathe setup's work: on the spindle axis (mitcad#1869).
            value["work"] = Self::turn_frame_json(&self.turn_frame(setup));
            value["turning"] = json!(true);
        } else {
            value["work"] = Self::cam_frame_json(&frame);
            // Each toolpath pattern's copies as they are cut (PT1): numbers
            // and places, the values worked out; or its error.
            if let (Ok(sf), Some(list)) = (
                &frame,
                value.get_mut("patterns").and_then(Value::as_array_mut),
            ) {
                for (pattern, row) in setup.patterns.iter().zip(list.iter_mut()) {
                    self.cam_pattern_row(setup, pattern, sf, row);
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
        if let Some(posted) = self.state().cam.posted.iter().find(|p| p.setup == setup.id) {
            value["last_post"] = json!({"date": posted.date, "dialect": posted.dialect,
                                         "units": posted.units, "lines": posted.lines});
        }
        value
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

// The places and heights of the notes and refusals (mitcad#6648).
#[cfg(test)]
mod note_places_tests;

// What the Manufacturing Check asks of the setups and the tool libraries
// (mitcad#7292).
pub mod part_check;
