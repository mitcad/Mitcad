// SPDX-License-Identifier: MIT
//! Slope finishing (docs/cam.md, "3-axis machining"): loops or parallel
//! rows on the shallow ground and level passes round the steep walls in one
//! operation, both spaced by one cusp height.
//!
//! - **The split.** The tool is dropped once on a grid; each node is
//!   shallow or steep by the slope of what the tool rests on there. A wide
//!   patch within [`BAND`] of the split angle goes one way as a whole: to
//!   the side it borders clearly more, else steep. So a face at exactly
//!   the split angle is cut by one kind of pass, whatever the mesh's
//!   rounding. Where the ground turns through the split the slope is the
//!   mean round a place, not that of one triangle of the mesh. A patch narrower than the tool's radius, all of it close to
//!   the split, joins the ground round it.
//! - **The spacing.** A ball of radius `r` leaves a cusp `h` between two
//!   passes `s = 2 √(2 r h - h²)` apart along a plane. The loops are `s`
//!   apart along the surface. Rows are widest apart along it at the split
//!   angle `a`, and so are levels: their stepover is `s cos a`, the step
//!   down `s sin a`. A bull nose counts with its corner radius. In a hollow
//!   hardly larger than the ball the cusp comes out higher.
//! - **The overlap.** The shallow passes run on over the border by the
//!   overlap (three stepovers when none is given), measured along the surface,
//!   so that they do not climb a wall they stop at. So do the levels at the
//!   foot of a wall, and where nothing but the walls is cut. At its top they
//!   end at the border: on the shallow ground there they would cross its
//!   passes and leave marks where they start and stop. Where a pass would
//!   stop only to go on again soon, it is carried through as long as it stays
//!   within one more spacing of its own ground.
//! - **Sharp edges.** Where the tool rolls over a sharp edge of the part
//!   it touches nothing but the edge: a pass goes round it only by the
//!   overlap, from the face the pass is for. Over the edge of a step lower
//!   than the tool's corner radius it is down on the ground below before it
//!   comes to the step's wall: the shallow passes go over such a step, and
//!   no level round it. Where the tool rests on two edges at once, over a
//!   groove it does not fit into, the shallow passes cut as deep as it
//!   goes. With `contact_only` a pass goes round an edge that ends the
//!   ground (the boundary runs along it, or the face behind it is left out)
//!   by no more than half the way to the next one: it is there only where
//!   the edge would else stand higher than the cusps. The overlap stops
//!   there too, and a groove between two such edges is left to a smaller
//!   tool.
//! - **Level floors** are left out unless asked for (Horizontal finishing
//!   cuts them), but for the overlap; the walls get a pass at the height
//!   of each floor, and so does the foot of a step too low for levels.
//! - **Faces to avoid** ([`Avoid`]): wherever the tool would come nearer to
//!   them than their clearance nothing is cut, by either kind of pass, and
//!   no way from cut to cut goes there. The passes end at that line,
//!   without an overlap. Over a level face to avoid the walls get a last
//!   pass at the clearance. The retract height must be over them with it.
//! - **The loops** ([`scallop`]) follow the outline of the shallow ground
//!   and step over from one to the next.
//! - **The rows** zigzag: from the end of a row along the surface to the
//!   nearest row beside it, when that is at most two tool diameters away
//!   and the way stays on the ground the rows cut. Each area is finished
//!   before the next.
//! - **The levels** ([`walls`]) go down wall by wall: from a loop down
//!   along the wall to the loop below it, or in one spiral. A pass waits
//!   while a pass higher up within a tool diameter of it is still to be
//!   cut, so two walls close together go down level by level, side by side.
//!   An open stretch is cut one way: the tool goes back over it, a little
//!   higher, when that is quicker than lifting, or both ways when asked.
//! - **The order.** Walls and shallow areas by their highest points, or
//!   one kind of them first ([`SlopeOrder`]).
//! - **Arcs** ([`arcs`]) stand for the short lines of the cuts wherever one
//!   is as near to the part as they are.
//! - An arc leads into each cut and out of it. The tool stays down to the
//!   next one where the way over ground already cut is short.
//! - **Low lifts** ([`been`]). From cut to cut farther away it goes up only
//!   as far as the part and what may still stand need, and 2 mm more, where
//!   the way lies over ground this path has cut before; the last stepover
//!   beside a pass counts as cut, and is gone over at the cutting feed.
//!   Over any other ground it goes at the retract height, as nothing is
//!   known of the stock there, and so it does where the low way would come
//!   too near to the faces to avoid or leave the boundary. No rapid is
//!   below that but the one down to the feed height: the low ways are at a
//!   feed.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as Order};

use serde::{Deserialize, Serialize};

use super::path::Area;
use super::raster::{Probe, runs, stretches};
use super::surface::{Contact, Surface, SurfaceCutter};
use super::waterline::pieces_of;
use super::zlevel::{
    Grid, TOLERANCE, check_surface_op, free_chains, grid_step, polygon, simplified, simplified_by,
    simplified_loop, travel,
};
use super::{Depths, Direction, Heights};
use crate::CamError;
use crate::geom::{Contour, Region};
use crate::stock::Cutter;
use crate::stop;
use crate::tool::{Cutting, Tool, ToolShape};
use crate::toolpath::{P3, PathBuilder, Toolpath};

mod arcs;
mod been;
mod field;
mod scallop;
mod walls;

use arcs::with_arcs;
use been::Been;
use field::{Border, Field};
use scallop::{Joining, Rings, Run};
use walls::Walls;

type P2 = [f64; 2];

/// The faces the tool keeps away from.
#[derive(Clone, Copy)]
pub struct Avoid<'a> {
    pub faces: &'a Surface,
    /// How far from them it stays (mm): no less than the stock to leave.
    pub clearance: f64,
}

/// How much farther than the clearance the tool stays from the faces to
/// avoid (mm): one that rests on such a face with its own stock left on it
/// is on it, not beside it.
const OFF: f64 = 0.01;

/// The faces to avoid, and the cutter grown by the way to them.
struct KeptOff<'a> {
    faces: &'a Surface,
    grown: SurfaceCutter,
    off: f64,
}

impl KeptOff<'_> {
    /// Whether the tool with its tip at `p`, `z` comes too near to them.
    fn holds(&self, p: P2, z: f64) -> bool {
        self.faces.rests_above(&self.grown, p, z - self.off)
    }
}

/// The angle between shallow and steep when none is set (degrees).
pub const DEFAULT_SPLIT: f64 = 30.0;

/// The cusp height when none is set (mm): a finish to be left as it is.
pub const DEFAULT_CUSP: f64 = 0.005;

/// The levels leave the cusp height on walls this steep (degrees) and
/// steeper, or on all of them when the split is steeper; on the ground from
/// the split up to it they are as far apart, their cusps up to three times
/// as high (at 30 degrees).
const FULL_STEEP: f64 = 60.0;

/// How many stepovers the passes run on over the border when no overlap is
/// set.
const OVERLAP_STEPS: f64 = 3.0;

/// How near the split angle ground is taken as a whole patch (degrees).
const BAND: f64 = 1.0;

/// A patch goes shallow when it borders shallow ground this many times as
/// much as steep; else steep.
const CLEARLY: f64 = 1.25;

/// How far from the split angle a narrow patch may be to join the ground
/// round it (degrees): the cusp there is at most a fifth higher.
const NARROW: f64 = 5.0;

/// The steepest ground the loops' overlap runs on to (degrees): seen from
/// above, loops on a steeper wall are too close together to tell apart. No
/// round number: on a wall drafted at just this angle each node would go
/// its own way by the mesh's rounding.
const STEEPEST: f64 = 71.3;

/// The least the tool leans from every face at the contact for an edge to be
/// sharp (degrees): the meshes of curved faces turn at most 10 degrees from
/// one triangle to the next.
const SHARP: f64 = 7.0;

/// How near the contact the triangles are that meet there (mm).
const AT: f64 = 2e-3;

/// How far above a level the tool may rest and still be free there (mm):
/// a floor at the level.
const HAIR: f64 = 1e-6;

/// The most levels cut: a wall of 6 m at the step down of the usual cusps.
const MOST_LEVELS: f64 = 20_000.0;

/// The most loops told apart between two nodes of the grid; closer ones are
/// more than there is room for.
const MOST_IN_A_CELL: f64 = 25.0;

/// Said of loops there is no room for.
const TOO_FINE: &str =
    "The stepover is too small for this area: set a larger one, or pick a smaller Boundary.";

/// How far over a pass just cut the tool goes back (mm).
const BACK_LIFT: f64 = 0.5;

/// The rapids' feed taken to weigh going back against lifting (mm/min).
const RAPID: f64 = 10_000.0;

/// A way down steeper than this runs at the plunge feed (the fall over the
/// way across): a link, and a row over a small step.
const LINK_FALL: f64 = 1.0;
const ROW_FALL: f64 = 3.7;

/// How the shallow ground is cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShallowPasses {
    /// Loops that follow the ground's outline, evenly apart along the
    /// surface.
    #[default]
    Scallop,
    /// Straight rows side by side.
    Parallel,
}

/// Which ground gets its passes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlopeAreas {
    #[default]
    Both,
    Steep,
    Shallow,
}

/// What is cut first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlopeOrder {
    /// Walls and shallow ground by their tops, the highest first.
    #[default]
    TopFirst,
    /// All the walls, then the shallow ground.
    SteepFirst,
    /// The shallow ground, then the walls.
    ShallowFirst,
}

/// Ground this little below the bottom still counts (mm): a floor the
/// bottom was picked on.
const AT_BOTTOM: f64 = 1e-4;

/// The radius of the arcs into and out of a cut, of the tool's diameter.
const ROUND_IN: f64 = 0.1;

/// How far the tool goes on round a loop it has cut to come to the next one
/// without lifting, of its diameter.
const WALK: f64 = 4.0;

/// A slope finishing operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SlopeOp {
    /// Where the tool's center goes; all over the bodies when none.
    #[serde(default)]
    pub boundary: Option<Region>,
    /// How the shallow ground is cut.
    #[serde(default)]
    pub shallow: ShallowPasses,
    /// The rows' direction (degrees from X, counter-clockwise).
    #[serde(default)]
    pub angle: f64,
    /// Ground steeper than this gets levels, the rest loops or rows (degrees from
    /// the horizontal, 5 to 85); 30 when none.
    #[serde(default)]
    pub split: Option<f64>,
    /// The cusp height the passes leave (mm); 0.005 when none.
    #[serde(default)]
    pub cusp: Option<f64>,
    /// The distance between rows, or between loops along the surface (mm);
    /// from the cusp height when none.
    #[serde(default)]
    pub stepover: Option<f64>,
    /// The distance between levels (mm); from the cusp height when none.
    #[serde(default)]
    pub step_down: Option<f64>,
    /// How far the passes run on over the border (mm along the surface), the
    /// levels not over the top of a wall unless they are cut alone; three
    /// stepovers when none.
    #[serde(default)]
    pub overlap: Option<f64>,
    /// Cut level floors too.
    #[serde(default)]
    pub floors: bool,
    /// Round a sharp edge with nothing to cut on its other side no farther
    /// than the edge's own finish needs, instead of by the overlap.
    #[serde(default)]
    pub contact_only: bool,
    /// The walls only, or the shallow ground only.
    #[serde(default)]
    pub areas: SlopeAreas,
    /// Only ground at least this steep, and at most (degrees from the
    /// horizontal); any when none.
    #[serde(default)]
    pub slope_from: Option<f64>,
    #[serde(default)]
    pub slope_to: Option<f64>,
    /// What is cut first.
    #[serde(default)]
    pub order: SlopeOrder,
    /// All walls down to one level before the next.
    #[serde(default)]
    pub by_depth: bool,
    /// From level to level, and from loop to loop, all the way round.
    #[serde(default)]
    pub spiral_steep: bool,
    #[serde(default)]
    pub spiral_shallow: bool,
    /// The levels' direction along the walls.
    #[serde(default)]
    pub direction: Direction,
    /// Open stretches of the levels to and fro.
    #[serde(default)]
    pub both_ways: bool,
    /// The stock's top.
    pub top: f64,
    /// The lowest the tip goes.
    pub bottom: f64,
    pub heights: Heights,
    #[serde(default)]
    pub stock_to_leave: f64,
    pub cutting: Cutting,
    /// The feed back over a pass just cut (mm/min); the cutting feed when
    /// none.
    #[serde(default)]
    pub no_engagement_feed: Option<f64>,
    /// The feed of the low ways from cut to cut when no
    /// `no_engagement_feed` is given: the machine's fastest (mm/min).
    #[serde(default)]
    pub fast_feed: Option<f64>,
    /// No way across is lower than this (mm): the clamps.
    #[serde(default)]
    pub lowest_way: Option<f64>,
    /// How far the path may be from the exact one between its points
    /// (mm); 0.01 when none.
    #[serde(default)]
    pub tolerance: Option<f64>,
}

/// How far apart a slope finishing's passes are (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlopeSpacing {
    pub stepover: f64,
    pub step_down: f64,
}

/// A slope finishing's toolpath.
#[derive(Clone, Debug, PartialEq)]
pub struct SlopePath {
    pub toolpath: Toolpath,
    /// How often the tool goes up to the retract height between cuts.
    pub lifts: usize,
    /// How often it goes up less than that.
    pub low_lifts: usize,
    /// Level floors were left out.
    pub floors_left: bool,
}

impl SlopeOp {
    pub fn split_angle(&self) -> f64 {
        self.split.unwrap_or(DEFAULT_SPLIT)
    }

    pub fn cusp_height(&self) -> f64 {
        self.cusp.unwrap_or(DEFAULT_CUSP)
    }

    /// The least and the most slope that is cut, a hair wider: a face of
    /// exactly that slope is cut.
    fn slope_range(&self) -> Result<[f64; 2], CamError> {
        const WIDER: f64 = 0.05;
        let (from, to) = (
            self.slope_from.unwrap_or(0.0),
            self.slope_to.unwrap_or(90.0),
        );
        if !(from >= 0.0 && to <= 90.0 && from < to) {
            return Err(CamError::new(
                "The slopes to cut go from 0 to 90 degrees, the first less than the second.",
            ));
        }
        Ok([from - WIDER, to + WIDER])
    }

    /// How far the passes run on over the border: as set, else three
    /// stepovers, and at least as far as they are apart along the surface
    /// at the split.
    pub fn overlap_for(&self, spacing: SlopeSpacing) -> f64 {
        self.overlap.unwrap_or_else(|| {
            let step = spacing.stepover / self.flat_share();
            (OVERLAP_STEPS * step).max(self.along(spacing))
        })
    }

    /// How far apart the passes are along the surface at the split.
    fn along(&self, spacing: SlopeSpacing) -> f64 {
        let (sin, _) = self.split_angle().to_radians().sin_cos();
        (spacing.stepover / self.flat_share()).max(spacing.step_down / sin)
    }

    /// The stepover for each millimetre between two shallow passes along
    /// the surface at the split: the loops are as far apart along it, the
    /// rows seen from above.
    fn flat_share(&self) -> f64 {
        match self.shallow {
            ShallowPasses::Scallop => 1.0,
            ShallowPasses::Parallel => self.split_angle().to_radians().cos(),
        }
    }

    /// The distances between the passes for `tool` (see the module
    /// documentation).
    pub fn spacing(&self, tool: &Tool) -> Result<SlopeSpacing, CamError> {
        let split = self.split_angle();
        if !(split.is_finite() && (5.0..=85.0).contains(&split)) {
            return Err(CamError::new(
                "The split angle must be from 5 to 85 degrees.",
            ));
        }
        if matches!(tool.shape, ToolShape::TaperedBall { .. }) {
            // How it tells steep ground from shallow takes the place the
            // tool touches for one on its end, never on a cone's side.
            return Err(CamError::new(
                "Slope Finishing does not cut with a tapered mill yet: use Raster Finishing and Waterline Finishing.",
            ));
        }
        let round = SurfaceCutter::of_tool(tool)?.corner;
        let by_cusp = || -> Result<f64, CamError> {
            if round <= 1e-9 {
                return Err(CamError::new(
                    "A flat end mill leaves steps, not cusps: set the stepover and the step down, or use a ball or bull nose end mill.",
                ));
            }
            let h = self.cusp_height();
            if !(h.is_finite() && h > 0.0) {
                return Err(CamError::new("The cusp height must be more than zero."));
            }
            if h >= round {
                return Err(CamError::new(
                    "The cusp height must be less than the radius of the tool's corner.",
                ));
            }
            Ok(2.0 * (2.0 * round * h - h * h).sqrt())
        };
        let sin = split.max(FULL_STEEP).to_radians().sin();
        let stepover = match self.stepover {
            Some(s) => s,
            None => by_cusp()? * self.flat_share(),
        };
        let step_down = match self.step_down {
            Some(s) => s,
            None => by_cusp()? * sin,
        };
        if !(stepover.is_finite() && stepover > 0.0) {
            return Err(CamError::new("The stepover must be more than zero."));
        }
        if stepover > tool.diameter + 1e-9 {
            return Err(CamError::new(
                "The stepover must not be more than the tool's diameter.",
            ));
        }
        if !(step_down.is_finite() && step_down > 0.0) {
            return Err(CamError::new("The step down must be more than zero."));
        }
        Ok(SlopeSpacing {
            stepover,
            step_down,
        })
    }
}

fn dist2(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn dist3(a: P3, b: P3) -> f64 {
    dist2([a[0], a[1]], [b[0], b[1]]).hypot(a[2] - b[2])
}

fn xy(p: P3) -> P2 {
    [p[0], p[1]]
}

fn length(points: &[P3]) -> f64 {
    points.windows(2).map(|w| dist3(w[0], w[1])).sum()
}

/// The distance from `p` to the line from `a` to `b`.
fn off_line(p: P3, a: P3, b: P3) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
    let len2 = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    let t = if len2 > 0.0 {
        ((v[0] * d[0] + v[1] * d[1] + v[2] * d[2]) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist3(p, [a[0] + t * d[0], a[1] + t * d[1], a[2] + t * d[2]])
}

/// `work` for each number below `n`, spread over the processor's cores;
/// the answers in order. Refused once a Cancel is asked for
/// ([`crate::stop`]), which the threads ask too.
pub(super) fn spread<T: Send>(
    n: usize,
    work: impl Fn(usize) -> T + Sync,
) -> Result<Vec<T>, CamError> {
    // Often enough to stop soon, and no more: there may be millions.
    let often = (n / 1000).max(1);
    let workers = std::thread::available_parallelism()
        .map_or(1, |w| w.get())
        .min(n);
    if workers <= 1 {
        let one = |i: usize| -> Result<T, CamError> {
            if i.is_multiple_of(often) {
                stop::check()?;
            }
            Ok(work(i))
        };
        return (0..n).map(one).collect();
    }
    let asking = stop::asking();
    let next = AtomicUsize::new(0);
    let stopped = AtomicBool::new(false);
    let mut done: Vec<(usize, T)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    let _stop = stop::stop_when(asking.clone());
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Order::Relaxed);
                        if i >= n || stopped.load(Order::Relaxed) {
                            return mine;
                        }
                        if i.is_multiple_of(often) && stop::asked() {
                            stopped.store(true, Order::Relaxed);
                            return mine;
                        }
                        mine.push((i, work(i)));
                    }
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|t| match t.join() {
                Ok(mine) => mine,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    if stopped.into_inner() {
        return Err(CamError::new(stop::STOPPED));
    }
    done.sort_by_key(|d| d.0);
    Ok(done.into_iter().map(|d| d.1).collect())
}

/// What the tool rests on at a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    /// Nothing above the bottom.
    Void,
    /// A level floor that is left out.
    Floor,
    /// Ground of a slope that is left out.
    Out,
    /// Too near to the faces to avoid.
    Kept,
    /// Nothing but a sharp edge.
    Edge,
    /// One with nothing to cut on its other side ([`Ground::find_rims`]).
    Rim,
    Shallow,
    Steep,
}

/// A face at a contact.
struct Face {
    /// Its normal, turned up.
    normal: [f64; 3],
    /// Its angle from the horizontal (degrees).
    slope: f64,
    /// How far the tool leans over it from standing square on it
    /// (radians): nothing but on an edge.
    lean: f64,
    /// Whether it is a level floor that is left out.
    floor: bool,
}

/// The ground under the tool: where it is shallow and where steep.
struct Ground<'a> {
    surface: &'a Surface,
    /// The tool's cutter grown by the stock to leave (`lift`).
    grown: SurfaceCutter,
    lift: f64,
    kept_off: Option<KeptOff<'a>>,
    bottom: f64,
    split: f64,
    /// The slopes that are cut.
    slopes: [f64; 2],
    /// The triangles of the level floors left out, and how far from the
    /// tool's axis it rests on them.
    floors: Vec<bool>,
    on_floor: f64,
    overlap: f64,
    /// Whether nothing but the walls is cut.
    walls_alone: bool,
    /// How much farther a pass may go to join two stretches.
    join: f64,
    /// Where the passes stop at the rims of what is cut: how far apart they
    /// are, and the boundary.
    at_rims: Option<SlopeSpacing>,
    area: Option<&'a Area>,
    /// The nodes on the rims, each with the way over the edge.
    rims: BTreeMap<usize, P2>,
    grid: Grid,
    /// The tip's height where the cutter rests at each node.
    rests: Vec<f64>,
    sides: Vec<Side>,
    /// The slope at each node (degrees), as [`Ground::by_slope`] has it.
    leans: Vec<f32>,
    /// The slope round each node where the ground only turns through the
    /// split angle, NaN at the others ([`Ground::even_out`]).
    even: Vec<f32>,
    /// The nodes whose side came from their patch: how near the split angle
    /// (degrees) the places round them take it too, 0 for the others.
    settled: Vec<f32>,
    /// The ways the passes cut on, and those they may take to join two
    /// stretches where they are others: over the rims too.
    cuts: Ways,
    joins: Option<Ways>,
    /// The nodes of the shallow ground at the top of a wall.
    tops: Vec<bool>,
    /// The nodes where the tool rolls over the edge of a step too low for
    /// it to come to the step's wall.
    low: Vec<bool>,
}

/// How far along the surface each node is from the ground of a side, as far
/// as the overlap needs.
#[derive(Default)]
struct Ways {
    to_shallow: Vec<f64>,
    to_steep: Vec<f64>,
    /// To shallow ground without crossing a wall.
    to_loops: Vec<f64>,
}

/// The nodes beside node `k` of a grid: up to four, or eight.
fn beside(grid: &Grid, k: usize, corners: bool) -> impl Iterator<Item = usize> {
    let (nx, ny) = (grid.nx as isize, grid.ny as isize);
    let (i, j) = ((k % grid.nx) as isize, (k / grid.nx) as isize);
    const STEPS: [(isize, isize); 8] = [
        (1, 0),
        (-1, 0),
        (0, 1),
        (0, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
        (-1, -1),
    ];
    STEPS
        .into_iter()
        .take(if corners { 8 } else { 4 })
        .filter_map(move |(di, dj)| {
            let (a, b) = (i + di, j + dj);
            (a >= 0 && b >= 0 && a < nx && b < ny).then_some((b * nx + a) as usize)
        })
}

/// The nodes joined to `start` for which `same` holds.
fn patch(grid: &Grid, start: usize, seen: &mut [bool], same: impl Fn(usize) -> bool) -> Vec<usize> {
    let mut out = vec![start];
    seen[start] = true;
    let mut next = 0;
    while next < out.len() {
        let k = out[next];
        next += 1;
        for n in beside(grid, k, false) {
            if !seen[n] && same(n) {
                seen[n] = true;
                out.push(n);
            }
        }
    }
    out
}

impl<'a> Ground<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        surface: &'a Surface,
        grown: SurfaceCutter,
        lift: f64,
        kept_off: Option<KeptOff<'a>>,
        bottom: f64,
        split: f64,
        slopes: [f64; 2],
        leave_floors: bool,
        overlap: f64,
        walls_alone: bool,
        join: f64,
        at_rims: Option<SlopeSpacing>,
        area: Option<&'a Area>,
        grid: Grid,
    ) -> Result<Ground<'a>, CamError> {
        let mut floors = Vec::new();
        if leave_floors {
            floors = vec![false; surface.facet_count()];
            for area in surface.level_areas() {
                for f in area.facets {
                    floors[f as usize] = true;
                }
            }
        }
        let mut ground = Ground {
            surface,
            grown,
            lift,
            kept_off,
            bottom,
            split,
            slopes,
            floors,
            on_floor: grown.flat_radius() + 1e-6,
            overlap,
            walls_alone,
            join,
            at_rims,
            area,
            rims: BTreeMap::new(),
            grid,
            rests: Vec::new(),
            sides: Vec::new(),
            leans: Vec::new(),
            even: Vec::new(),
            settled: Vec::new(),
            cuts: Ways::default(),
            joins: None,
            tops: Vec::new(),
            low: Vec::new(),
        };
        let nx = grid.nx;
        let rows: Vec<Vec<(f64, f32, Side)>> = spread(grid.ny, |j| {
            (0..nx)
                .map(|i| {
                    let p = grid.node(i, j);
                    let contact = surface.drop_cutter(&grown, p);
                    let rest = contact.map_or(f64::NEG_INFINITY, |c| c.z + lift);
                    let contact = contact.filter(|_| rest > bottom - AT_BOTTOM);
                    let (side, slope) = ground.by_slope(p, contact.as_ref());
                    (rest, slope as f32, side)
                })
                .collect()
        })?;
        let nodes = nx * grid.ny;
        let mut slopes = Vec::with_capacity(nodes);
        ground.rests.reserve(nodes);
        ground.sides.reserve(nodes);
        for (rest, slope, side) in rows.into_iter().flatten() {
            ground.rests.push(rest);
            slopes.push(slope);
            ground.sides.push(side);
        }
        ground.even_out(&mut slopes);
        let touches = ground.find_grooves()?;
        ground.settle(&slopes);
        ground.find_low_steps(&touches);
        ground.join_narrow(&slopes);
        ground.leans = slopes;
        ground.find_rims()?;
        let shallow = ground.border_of(Side::Shallow)?;
        let steep = ground.border_of(Side::Steep)?;
        let ways = |over_rims: bool| -> Result<Ways, CamError> {
            let of = |side, border, gently| -> Result<Vec<f64>, CamError> {
                stop::check()?;
                Ok(ground.ways_from(side, border, gently, over_rims))
            };
            Ok(Ways {
                to_shallow: of(Side::Shallow, &shallow, false)?,
                to_steep: of(Side::Steep, &steep, false)?,
                to_loops: of(Side::Shallow, &shallow, true)?,
            })
        };
        let cuts = ways(false)?;
        let rims = !ground.rims.is_empty();
        let joins = rims.then(|| ways(true)).transpose()?;
        ground.tops = ground.find_tops(&cuts.to_steep);
        ground.cuts = cuts;
        ground.joins = joins;
        stop::check()?;
        Ok(ground)
    }

    /// The ways that may be taken to join two stretches.
    fn joins(&self) -> &Ways {
        self.joins.as_ref().unwrap_or(&self.cuts)
    }

    /// The side of a place by its own slope, and that slope (degrees): the
    /// face's where the tool begins to roll over its sharp edge.
    fn by_slope(&self, p: P2, contact: Option<&Contact>) -> (Side, f64) {
        let Some(c) = contact else {
            return (Side::Void, 0.0);
        };
        if self.keeps_off(p, c.z + self.lift) {
            return (Side::Kept, c.slope());
        }
        if !self.floors.is_empty()
            && c.normal[2] > 1.0 - 1e-9
            && self.surface.near(&self.floors, p, self.on_floor)
        {
            return (Side::Floor, 0.0);
        }
        let mut slope = c.slope();
        if let Some(faces) = self.faces(p, c)
            && let Some(nearest) = faces.iter().min_by(|a, b| a.lean.total_cmp(&b.lean))
        {
            let sharp = SHARP.to_radians();
            let farthest = faces.iter().map(|f| f.lean).fold(0.0, f64::max);
            // A pass round a wall's own corner is one along the wall.
            let corner = |f: &Face| f.slope > self.split && slope > f.slope - SHARP;
            if nearest.lean > sharp && !faces.iter().any(corner) {
                return (Side::Edge, slope);
            }
            if nearest.lean <= sharp && nearest.floor {
                return (Side::Floor, slope);
            }
            if nearest.lean <= sharp && nearest.lean + farthest > 2.0 * sharp {
                slope = nearest.slope;
            }
        }
        let [least, most] = self.slopes;
        let side = if slope < least || slope > most {
            Side::Out
        } else {
            self.either(slope)
        };
        (side, slope)
    }

    /// Whether the tool with its tip at `p`, `z` is too near to the faces to
    /// avoid.
    fn keeps_off(&self, p: P2, z: f64) -> bool {
        self.kept_off.as_ref().is_some_and(|k| k.holds(p, z))
    }

    /// The same where the tool rests.
    fn keeps_off_at(&self, p: P2) -> bool {
        self.kept_off.is_some() && self.keeps_off(p, self.rest_at(p))
    }

    /// The steepest ground the loops run on (degrees): up a wall their
    /// overlap ends there, where the levels go on.
    fn steepest(&self) -> f64 {
        STEEPEST.max(self.split + 5.0)
    }

    /// The rise between two places `far` apart that is no wall between them.
    fn climbs(&self, rise: f64, far: f64) -> bool {
        rise.abs() <= (self.steepest() + 2.0).to_radians().tan() * far + HAIR
    }

    /// Whether the loops may go from a node to the one beside it: it is not
    /// on a wall, nor is there one between them.
    fn gentle(&self, k: usize, n: usize) -> bool {
        let far = dist2(self.node(k), self.node(n));
        f64::from(self.leans[n]) <= self.steepest()
            && self.climbs(self.height(n) - self.height(k), far)
    }

    /// The same for a place `far` from node `k`.
    fn gentle_at(&self, k: usize, p: P2, far: f64) -> bool {
        let contact = self
            .surface
            .drop_cutter(&self.grown, p)
            .filter(|c| c.z + self.lift > self.bottom - AT_BOTTOM);
        let z = contact.map_or(self.bottom, |c| c.z + self.lift);
        self.by_slope(p, contact.as_ref()).1 <= self.steepest()
            && self.climbs(z - self.height(k), far)
    }

    /// The place on the part the tool touches at `p`; none where the flat
    /// of its end does, or a sharp corner.
    fn touched(&self, p: P2, c: &Contact) -> Option<P3> {
        let corner = self.grown.corner;
        let flat = self.grown.flat_radius();
        let n = c.normal;
        let across = n[0].hypot(n[1]);
        if corner <= 1e-9 || (flat > 1e-9 && across < 1e-9) {
            return None;
        }
        let out = corner + if across > 1e-12 { flat / across } else { 0.0 };
        Some([
            p[0] - n[0] * out,
            p[1] - n[1] * out,
            c.z + corner * (1.0 - n[2]),
        ])
    }

    /// The faces that meet where the tool touches at `p`.
    fn faces(&self, p: P2, c: &Contact) -> Option<Vec<Face>> {
        let at = self.touched(p, c)?;
        let n = c.normal;
        let faces: Vec<Face> = self
            .surface
            .at(at, AT)
            .into_iter()
            .map(|(index, f)| Face {
                normal: f,
                slope: f[2].clamp(0.0, 1.0).acos().to_degrees(),
                lean: (n[0] * f[0] + n[1] * f[1] + n[2] * f[2])
                    .abs()
                    .min(1.0)
                    .acos(),
                floor: self.floors.get(index as usize) == Some(&true),
            })
            .collect();
        (!faces.is_empty()).then_some(faces)
    }

    /// Where the tool at `p` rolls over the top edge of a wall: whether it
    /// is no farther from the wall than the overlap, or on a `rim` than that
    /// needs. None when it touches no wall there.
    fn over_a_wall(&self, p: P2, c: &Contact, rim: bool) -> Option<bool> {
        let steepest = self
            .faces(p, c)?
            .iter()
            .map(|f| f.slope)
            .fold(0.0, f64::max);
        let round = match self.at_rims {
            Some(s) if rim => s.step_down / steepest.to_radians().sin() / 2.0,
            _ => self.overlap,
        };
        let most = (round / self.grown.corner).to_degrees();
        (steepest > self.split - BAND).then(|| steepest - c.slope() <= most)
    }

    /// Whether the steep ground nearest to the shallow ground at `p` is below
    /// it, not above: at the top of a wall, not at its foot.
    fn over_the_steep(&self, p: P2) -> bool {
        let ways = &self.cuts.to_steep;
        (self.corners(p).into_iter())
            .filter(|&k| self.sides[k] != Side::Steep && ways[k].is_finite())
            .min_by(|&a, &b| ways[a].total_cmp(&ways[b]))
            .is_some_and(|k| self.tops[k])
    }

    /// The nodes `ways` leads to from steep ground below them. It shows
    /// beside that ground, and goes on from there with the ways: farther
    /// off the shallow ground may be level, or fall the other way.
    fn find_tops(&self, ways: &[f64]) -> Vec<bool> {
        let steep = |k: usize| self.sides[k] == Side::Steep;
        let mut reached: Vec<usize> = (0..ways.len())
            .filter(|&k| ways[k].is_finite() && !steep(k))
            .collect();
        reached.sort_by(|&a, &b| ways[a].total_cmp(&ways[b]));
        let mut tops = vec![false; ways.len()];
        for k in reached {
            let from = beside(&self.grid, k, true).min_by(|&a, &b| ways[a].total_cmp(&ways[b]));
            tops[k] = from.is_some_and(|n| match steep(n) {
                true => self.height(n) < self.height(k),
                false => tops[n],
            });
        }
        tops
    }

    /// Whether the tool at `p` rolls over an edge on the side the shallow
    /// passes come from, with ground of theirs under it.
    fn is_for_the_shallow(&self, p: P2, c: &Contact) -> bool {
        let [least, _] = self.slopes;
        let theirs = |f: &Face| !f.floor && (least..=self.split).contains(&f.slope);
        !self.walls_alone
            && c.slope() < self.split
            && self.faces(p, c).is_some_and(|f| f.iter().any(theirs))
    }

    /// The edges that end what is cut: the passes stop at them.
    fn find_rims(&mut self) -> Result<(), CamError> {
        if self.at_rims.is_none() {
            return Ok(());
        }
        let grid = self.grid;
        // (The shallow passes go over a low step: its wall has none else.)
        let mut seen: Vec<bool> = (self.sides.iter().zip(&self.low))
            .map(|(s, low)| *s == Side::Edge || *low)
            .collect();
        // Each with the way over the edge that led to it.
        let mut next: Vec<(usize, Option<P2>)> = (0..seen.len())
            .filter(|&k| seen[k])
            .map(|k| (k, None))
            .collect();
        while !next.is_empty() {
            let rims = spread(next.len(), |i| {
                let p = self.node(next[i].0);
                let c = self.surface.drop_cutter(&self.grown, p)?;
                let wall = |(f, cut): (Face, bool)| cut && f.slope > self.split;
                if self.low[next[i].0] && self.faces_cut(p, &c).into_iter().any(wall) {
                    return None;
                }
                self.on_a_rim(p, &c, next[i].1)
            })?;
            let found: Vec<(usize, P2)> = (next.iter().zip(rims))
                .filter_map(|(&(k, _), rim)| Some((k, rim?)))
                .collect();
            next.clear();
            for &(k, over) in &found {
                self.sides[k] = Side::Rim;
                self.low[k] = false;
                // On to where the tool lies on the face behind it.
                for n in beside(&grid, k, true) {
                    let ground = matches!(self.sides[n], Side::Shallow | Side::Steep);
                    if ground && !std::mem::replace(&mut seen[n], true) {
                        next.push((n, Some(over)));
                    }
                }
            }
            self.rims.extend(found);
        }
        Ok(())
    }

    /// The faces that meet under the tool at `p`, and whether each is cut:
    /// not when it is left out, nor when the tool is out of the boundary
    /// half a stepover on from where it comes to lie on it.
    fn faces_cut(&self, p: P2, c: &Contact) -> Vec<(Face, bool)> {
        let (Some(at), Some(faces), Some(steps)) =
            (self.touched(p, c), self.faces(p, c), self.at_rims)
        else {
            return Vec::new();
        };
        let [least, most] = self.slopes;
        let lies: Vec<P2> = faces
            .iter()
            .map(|f| std::array::from_fn(|k| at[k] + f.normal[k] * self.grown.radius))
            .collect();
        let cut = |(f, &here): (&Face, &P2)| {
            // On over the edge from where it lies on the others.
            let far = |a: &&P2, b: &&P2| dist2(**a, here).total_cmp(&dist2(**b, here));
            let from = lies.iter().max_by(far).copied().unwrap_or(here);
            let more = 0.5 * steps.stepover / dist2(from, here).max(1e-9);
            let on = std::array::from_fn(|k| here[k] + (here[k] - from[k]) * more);
            !f.floor
                && (least..=most).contains(&f.slope)
                && self.area.is_none_or(|a| a.contains(on))
        };
        let cuts: Vec<bool> = faces.iter().zip(&lies).map(cut).collect();
        faces.into_iter().zip(cuts).collect()
    }

    /// The way over the edge where the tool at `p` rolls from a face that is
    /// cut to one that is not. Behind the edge, `over` it, also where a strip
    /// no wider than half a stepover is left inside the boundary.
    fn on_a_rim(&self, p: P2, c: &Contact, over: Option<P2>) -> Option<P2> {
        let steps = self.at_rims?;
        let faces = self.faces_cut(p, c);
        let nearest = |cut: bool| {
            let those = faces.iter().filter(|f| f.1 == cut).map(|f| &f.0);
            those.min_by(|a, b| a.lean.total_cmp(&b.lean))
        };
        if let (Some(cut), Some(left)) = (nearest(true), nearest(false)) {
            // (Ground that only bends there runs on.)
            let turn: f64 = (0..3).map(|k| cut.normal[k] * left.normal[k]).sum();
            if turn > (2.0 * SHARP).to_radians().cos() {
                return None;
            }
            let way = [0, 1].map(|k| left.normal[k] - cut.normal[k]);
            let long = way[0].hypot(way[1]).max(1e-9);
            return (cut.lean > SHARP.to_radians() || left.lean < cut.lean)
                .then(|| way.map(|w| w / long));
        }
        let (over, area) = (over?, self.area?);
        let on = [0, 1].map(|k| p[k] + 0.5 * steps.stepover * over[k]);
        (!area.contains(on)).then_some(over)
    }

    /// Whether the tool at `p`, on a rim, is no farther from a shallow face
    /// that is cut than half the way to the next pass: the edge is finished
    /// by the one, or by the pass before it.
    fn finishes_edge(&self, p: P2, c: &Contact) -> bool {
        let stepover = self.at_rims.map_or(0.0, |s| s.stepover);
        let faces = self.faces_cut(p, c);
        faces.iter().any(|f| !f.1)
            && faces.iter().any(|(f, cut)| {
                *cut && f.slope <= self.split
                    && f.lean * self.grown.corner <= stepover / f.slope.to_radians().cos() / 2.0
            })
    }

    /// How far on to a rim the loops' outline goes: the tool leans over the
    /// edge by [`SHARP`] already where that begins.
    fn on_rim(&self) -> f64 {
        let round = SHARP.to_radians() * self.grown.corner;
        (self.at_rims).map_or(0.0, |s| (s.stepover / 2.0 - round).max(0.0))
    }

    /// Whether a slope is too near the split to be told by itself.
    fn unsure(&self, slope: f64) -> bool {
        (slope - self.split).abs() <= BAND
    }

    /// Where the tool changes from one sharp edge to another it lies in a
    /// groove too narrow for it: shallow ground, as low as it gets.
    /// Where the tool touches the sharp edges it rolls over.
    fn find_grooves(&mut self) -> Result<BTreeMap<usize, P3>, CamError> {
        let grid = self.grid;
        let edges: Vec<usize> = (0..self.sides.len())
            .filter(|&k| self.sides[k] == Side::Edge)
            .collect();
        let touches: BTreeMap<usize, P3> = spread(edges.len(), |i| {
            let p = self.node(edges[i]);
            let c = self.surface.drop_cutter(&self.grown, p)?;
            Some((edges[i], self.touched(p, &c)?))
        })?
        .into_iter()
        .flatten()
        .collect();
        // Going from one place to the next, the edge behind lets go and one
        // ahead takes over; stepping off onto a lower edge is not that, nor
        // falling off a wall higher than the tool's corner.
        let holds = self.grown.radius * (1.0 - 1e-3);
        let least = 0.05 * self.grown.corner;
        let lies_in = |k: usize, at: P3, n: usize, next: P3| {
            let (p, q) = (self.node(k), self.node(n));
            let d = dist2(p, q);
            let way = [(q[0] - p[0]) / d, (q[1] - p[1]) / d];
            let ahead = |c: P3, p: P2| (c[0] - p[0]) * way[0] + (c[1] - p[1]) * way[1];
            dist3(at, next) > 3.0 * grid.h
                && ahead(at, p) < -least
                && ahead(next, q) > least
                && dist2(xy(at), q).max(dist2(xy(next), p)) < holds
        };
        let grooves: Vec<usize> = touches
            .iter()
            .filter(|&(&k, &at)| {
                beside(&grid, k, true)
                    .any(|n| touches.get(&n).is_some_and(|&next| lies_in(k, at, n, next)))
            })
            .map(|(&k, _)| k)
            .collect();
        for k in grooves {
            self.sides[k] = Side::Shallow;
        }
        Ok(touches)
    }

    /// Where the tool rolls over the edge of a step lower than its radius
    /// it is down on the ground below before it comes to the step's wall:
    /// no level cuts that wall, so the shallow passes go over the edge.
    fn find_low_steps(&mut self, touches: &BTreeMap<usize, P3>) {
        self.low = vec![false; self.sides.len()];
        // From the lowest up: each place goes where the ground falls most.
        let mut order: Vec<usize> = touches.keys().copied().collect();
        order.sort_by(|&a, &b| self.rests[a].total_cmp(&self.rests[b]));
        let mut foot: BTreeMap<usize, usize> = BTreeMap::new();
        for k in order {
            let lowest = beside(&self.grid, k, true)
                .min_by(|&a, &b| self.rests[a].total_cmp(&self.rests[b]))
                .filter(|&n| self.rests[n] < self.rests[k]);
            let Some(n) = lowest else { continue };
            foot.insert(k, foot.get(&n).copied().unwrap_or(n));
        }
        for (k, n) in foot {
            // A groove stays one, and is no ground below a step.
            if self.sides[k] != Side::Edge {
                continue;
            }
            let ground =
                matches!(self.sides[n], Side::Shallow | Side::Floor) && !touches.contains_key(&n);
            self.low[k] =
                ground && touches[&k][2] - self.rests[n] < self.grown.corner * (1.0 - 1e-3);
        }
        for (side, low) in self.sides.iter_mut().zip(&self.low) {
            if *low {
                *side = Side::Shallow;
            }
        }
    }

    /// Where the ground only turns through the split angle the slope is the
    /// mean of what is round a node, up to the tool's radius each way: a
    /// mesh's triangles have one slope each, and the border of the shallow
    /// ground would go from triangle to triangle, and all the loops with it.
    fn even_out(&mut self, slopes: &mut [f32]) {
        /// How far from the split the slopes are that take part (degrees),
        /// and those that get the mean.
        const ROUND: f64 = 3.0 * NARROW;
        const NEAR: f64 = 2.0 * NARROW;
        let grid = self.grid;
        let off = |k: usize| (f64::from(slopes[k]) - self.split).abs();
        let turns =
            |k: usize| matches!(self.sides[k], Side::Shallow | Side::Steep) && off(k) <= ROUND;
        // Down to and left of each node: the slopes that take part, and how
        // many others there are.
        let wide = grid.nx + 1;
        let mut sums = vec![(0.0f64, 0u32); wide * (grid.ny + 1)];
        for j in 0..grid.ny {
            let mut row = (0.0, 0);
            for i in 0..grid.nx {
                let k = j * grid.nx + i;
                if turns(k) {
                    row.0 += f64::from(slopes[k]);
                } else {
                    row.1 += 1;
                }
                let below = sums[j * wide + i + 1];
                sums[(j + 1) * wide + i + 1] = (below.0 + row.0, below.1 + row.1);
            }
        }
        let mean = |k: usize| {
            let (i, j) = (k % grid.nx, k / grid.nx);
            [1.0, 0.5, 0.25].into_iter().find_map(|share| {
                let n = (share * self.grown.radius / grid.h).round().max(1.0) as usize;
                if i < n || j < n || i + n >= grid.nx || j + n >= grid.ny {
                    return None;
                }
                let at = |i: usize, j: usize| sums[j * wide + i];
                let (a, b) = (at(i - n, j - n), at(i + n + 1, j + n + 1));
                let (c, d) = (at(i + n + 1, j - n), at(i - n, j + n + 1));
                let count = ((2 * n + 1) * (2 * n + 1)) as f64;
                (a.1 + b.1 == c.1 + d.1).then(|| (a.0 + b.0 - c.0 - d.0) / count)
            })
        };
        self.even = (0..slopes.len())
            .map(|k| {
                let near = turns(k) && off(k) <= NEAR;
                near.then(|| mean(k)).flatten().unwrap_or(f64::NAN) as f32
            })
            .collect();
        for (k, &even) in self.even.iter().enumerate() {
            if !even.is_nan() {
                slopes[k] = even;
                self.sides[k] = self.either(f64::from(even));
            }
        }
    }

    /// The side of ground of this slope that is cut.
    fn either(&self, slope: f64) -> Side {
        if slope <= self.split {
            Side::Shallow
        } else {
            Side::Steep
        }
    }

    /// Patches of ground near the split angle go one way as a whole.
    fn settle(&mut self, slopes: &[f32]) {
        let grid = self.grid;
        let unsure: Vec<bool> = self
            .sides
            .iter()
            .zip(slopes)
            .map(|(s, &a)| matches!(s, Side::Shallow | Side::Steep) && self.unsure(f64::from(a)))
            .collect();
        // Whether a node has such ground all round it, a quarter of the tool's
        // radius each way.
        let wide = (self.grown.radius / 4.0 / grid.h).ceil() as isize;
        let amid = |k: usize| {
            let (i, j) = ((k % grid.nx) as isize, (k / grid.nx) as isize);
            (-wide..=wide).all(|dj| {
                (-wide..=wide).all(|di| {
                    let (i, j) = (i + di, j + dj);
                    i >= 0
                        && j >= 0
                        && (i as usize) < grid.nx
                        && (j as usize) < grid.ny
                        && unsure[j as usize * grid.nx + i as usize]
                })
            })
        };
        self.settled = vec![0.0; unsure.len()];
        let mut seen = vec![false; unsure.len()];
        for start in 0..unsure.len() {
            if seen[start] || !unsure[start] {
                continue;
            }
            let nodes = patch(&grid, start, &mut seen, |k| unsure[k]);
            // Where the ground only turns through the split angle, each place
            // goes by its own slope: the border is a line there, not the
            // grid's steps along it.
            if !nodes.iter().any(|&k| amid(k)) {
                continue;
            }
            let (mut shallow, mut steep) = (0usize, 0usize);
            for &k in &nodes {
                for n in beside(&grid, k, false).filter(|&n| !unsure[n]) {
                    match self.sides[n] {
                        Side::Shallow => shallow += 1,
                        Side::Steep => steep += 1,
                        _ => {}
                    }
                }
            }
            let side = if shallow as f64 > CLEARLY * steep as f64 {
                Side::Shallow
            } else {
                Side::Steep
            };
            for k in nodes {
                self.sides[k] = side;
                self.settled[k] = BAND as f32;
            }
        }
    }

    /// Patches narrower than the tool's radius and near the split angle
    /// join the ground round them when most of it is of the other side.
    fn join_narrow(&mut self, slopes: &[f32]) {
        let grid = self.grid;
        let sides = self.sides.clone();
        let mut seen: Vec<bool> = sides
            .iter()
            .map(|s| !matches!(s, Side::Shallow | Side::Steep))
            .collect();
        // The steps from a node to the nearest one of another side.
        let steps = (self.grown.radius / 2.0 / grid.h).ceil().max(1.0) as usize;
        for start in 0..sides.len() {
            if seen[start] {
                continue;
            }
            let side = sides[start];
            let nodes = patch(&grid, start, &mut seen, |k| sides[k] == side);
            if nodes
                .iter()
                .any(|&k| self.low[k] || (f64::from(slopes[k]) - self.split).abs() > NARROW)
            {
                continue;
            }
            let other = if side == Side::Steep {
                Side::Shallow
            } else {
                Side::Steep
            };
            let (mut round, mut to_other) = (0usize, 0usize);
            let mut rim = Vec::new();
            for &k in &nodes {
                let mut edge = false;
                for n in beside(&grid, k, false).filter(|&n| sides[n] != side) {
                    edge = true;
                    round += 1;
                    to_other += usize::from(sides[n] == other);
                }
                if edge {
                    rim.push(k);
                }
            }
            if 2 * to_other <= round {
                continue;
            }
            // Peeled from its rim inwards, is any of it left?
            let mut gone: BTreeMap<usize, ()> = rim.iter().map(|&k| (k, ())).collect();
            for _ in 1..steps {
                let mut inner = Vec::new();
                for &k in &rim {
                    for n in beside(&grid, k, false) {
                        if sides[n] == side && !gone.contains_key(&n) {
                            gone.insert(n, ());
                            inner.push(n);
                        }
                    }
                }
                if inner.is_empty() {
                    break;
                }
                rim = inner;
            }
            if gone.len() == nodes.len() {
                for k in nodes {
                    self.sides[k] = other;
                    self.settled[k] = NARROW as f32;
                }
            }
        }
    }

    /// The tip's height at a place, no lower than the bottom.
    fn rest_at(&self, p: P2) -> f64 {
        self.surface
            .drop_cutter(&self.grown, p)
            .map_or(self.bottom, |c| (c.z + self.lift).max(self.bottom))
    }

    /// The tip's height at a node, no lower than the bottom.
    fn height(&self, k: usize) -> f64 {
        self.rests[k].max(self.bottom)
    }

    /// How far over the border the distances are needed: the overlap, and
    /// what the grid may miss of the border's place.
    fn reach(&self) -> f64 {
        self.overlap + 1.5 * self.grid.h
    }

    /// The border of the ground of `side`.
    fn border_of(&self, side: Side) -> Result<Border, CamError> {
        let grid = self.grid;
        let inside = |k: usize| self.sides[k] == side;
        let pairs: Vec<(usize, usize)> = (0..self.sides.len())
            .filter(|&k| inside(k))
            .flat_map(|k| {
                beside(&grid, k, false)
                    .filter(|&n| !inside(n))
                    .map(move |n| (k, n))
            })
            .collect();
        // Where the side changes between two nodes; half way where the
        // nodes' own places do not say.
        let found = spread(pairs.len(), |i| {
            let (p, q) = (self.node(pairs[i].0), self.node(pairs[i].1));
            let at = |t: f64| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
            let is = |t: f64| {
                let at = at(t);
                let contact = self
                    .surface
                    .drop_cutter(&self.grown, at)
                    .filter(|c| c.z + self.lift > self.bottom - AT_BOTTOM);
                self.side(at, contact.as_ref()) == side
            };
            if !is(0.0) || is(1.0) {
                return (0.5, self.rest_at(at(0.5)));
            }
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..8 {
                let mid = (lo + hi) / 2.0;
                if is(mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            (lo, self.rest_at(at(lo)))
        })?;
        let found: BTreeMap<(usize, usize), (f64, f64)> = pairs.into_iter().zip(found).collect();
        let z: Vec<f64> = (0..self.rests.len()).map(|k| self.height(k)).collect();
        Ok(Field { grid: &grid, z: &z }.border(inside, |k, n| found[&(k, n)]))
    }

    /// The way along the surface from each node to the border of `side`, as
    /// far as the overlap needs; below 0 inside it. `gently`: only where the
    /// loops may go. `over_rims`: over the rims of what is cut too.
    fn ways_from(&self, side: Side, border: &Border, gently: bool, over_rims: bool) -> Vec<f64> {
        let grid = self.grid;
        let inside = |k: usize| self.sides[k] == side;
        let z: Vec<f64> = (0..self.rests.len()).map(|k| self.height(k)).collect();
        let field = Field { grid: &grid, z: &z };
        let most = self.reach() + self.join + 2.0 * grid.h;
        let goes = |k: usize, n: usize| {
            !inside(n)
                && (over_rims || self.sides[n] != Side::Rim)
                && (!gently || self.gentle(k, n))
        };
        let beside_it =
            |&&(n, _): &&(usize, f64)| beside(&grid, n, true).any(|k| inside(k) && goes(k, n));
        let seeds: Vec<(usize, f64)> = border.outer.iter().filter(beside_it).copied().collect();
        let mut ways = field.march(&seeds, most, goes);
        for (k, way) in ways.iter_mut().enumerate() {
            if inside(k) {
                *way = -grid.h;
            }
        }
        for &(k, d) in &border.inner {
            ways[k] = -d;
        }
        ways
    }

    /// The nodes round a place: the corners of its cell.
    fn corners(&self, p: P2) -> [usize; 4] {
        let at = |v: f64, o: f64, n: usize| {
            (((v - o) / self.grid.h).floor().max(0.0) as usize).min(n.saturating_sub(2))
        };
        let (i, j) = (
            at(p[0], self.grid.x0, self.grid.nx),
            at(p[1], self.grid.y0, self.grid.ny),
        );
        let k = j * self.grid.nx + i;
        [k, k + 1, k + self.grid.nx, k + self.grid.nx + 1]
    }

    fn node(&self, k: usize) -> P2 {
        self.grid.node(k % self.grid.nx, k / self.grid.nx)
    }

    /// The side of a place: its own slope's, or its patch's near the split.
    fn side(&self, p: P2, contact: Option<&Contact>) -> Side {
        let (mut side, mut slope) = self.by_slope(p, contact);
        if side == Side::Edge {
            // Over a low step as its nodes are.
            return self
                .corners(p)
                .into_iter()
                .filter(|&k| self.low[k] || matches!(self.sides[k], Side::Edge | Side::Rim))
                .min_by(|&a, &b| dist2(self.node(a), p).total_cmp(&dist2(self.node(b), p)))
                .map_or(side, |k| self.sides[k]);
        }
        if !matches!(side, Side::Shallow | Side::Steep) {
            return side;
        }
        if let Some(c) = contact
            && !self.rims.is_empty()
            && let Some(&over) = self.corners(p).iter().find_map(|k| self.rims.get(k))
            && self.on_a_rim(p, c, Some(over)).is_some()
        {
            return Side::Rim;
        }
        let even = self.between(&self.even, p);
        if !even.is_nan() {
            (side, slope) = (self.either(even), even);
        }
        let off = (slope - self.split).abs();
        if off > NARROW {
            return side;
        }
        self.corners(p)
            .into_iter()
            .filter(|&k| self.settled[k] > 0.0 && off <= f64::from(self.settled[k]))
            .min_by(|&a, &b| dist2(self.node(a), p).total_cmp(&dist2(self.node(b), p)))
            .map_or(side, |k| self.sides[k])
    }

    /// Whether ground `ways` leads to is within the overlap of the tool at
    /// `p`, its tip at `z`, or within `more` than that.
    fn near(&self, ways: &[f64], p: P2, z: f64, more: f64) -> bool {
        self.corners(p).into_iter().any(|k| {
            ways[k].is_finite() && {
                let [x, y] = self.node(k);
                ways[k].max(0.0) + dist3([x, y, self.height(k)], [p[0], p[1], z])
                    <= self.reach() + more
            }
        })
    }

    /// Whether the rows cut at a place.
    fn row_cuts(&self, p: P2, z: f64, contact: Option<&Contact>) -> bool {
        match self.side(p, contact) {
            Side::Shallow => true,
            Side::Kept => false,
            side => {
                let near = match (side, contact) {
                    (Side::Rim, Some(c)) => self.finishes_edge(p, c),
                    _ => self.near(&self.cuts.to_shallow, p, z, 0.0),
                };
                near && !self.keeps_off(p, z)
            }
        }
    }

    /// Whether a row may be there to join two stretches.
    fn row_joins(&self, p: P2, z: f64) -> bool {
        self.near(&self.joins().to_shallow, p, z, self.join) && !self.keeps_off(p, z)
    }

    /// Whether the levels cut at `p`, a free place at `z` beside the
    /// blocked one `inner`; `foot`: a floor is at that height.
    fn level_cuts(&self, p: P2, inner: P2, z: f64, foot: bool) -> bool {
        if self.keeps_off(p, z) {
            return false;
        }
        let contact = self.surface.run_into(&self.grown, inner, z - self.lift);
        let side = self.side(inner, contact.as_ref());
        // The loops go over a low step: no level round it but the one at its
        // foot, where it is steep under the tool; none of them runs there.
        if side == Side::Shallow
            && let (Side::Edge, slope) = self.by_slope(inner, contact.as_ref())
        {
            return foot && slope > self.split;
        }
        let over = match (side, &contact) {
            (Side::Steep, _) => Some(true),
            // Over the top of a wall the shallow passes run on alone.
            (Side::Shallow, _) if !self.walls_alone && self.over_the_steep(p) => Some(false),
            (Side::Edge, Some(c)) if self.is_for_the_shallow(inner, c) => Some(false),
            (Side::Edge, Some(c)) => self.over_a_wall(inner, c, false),
            (Side::Rim, Some(c)) => Some(self.over_a_wall(inner, c, true) == Some(true)),
            _ => None,
        };
        over.unwrap_or_else(|| self.near(&self.cuts.to_steep, p, z, 0.0))
    }

    /// Whether the tool with its tip at `p` is in the part by more than
    /// `most`, square to its surface.
    fn digs(&self, p: P3, most: f64) -> bool {
        let less = self.grown.grown(-most);
        self.surface
            .rests_above(&less, xy(p), p[2] + most - self.lift)
    }

    /// Whether an arc may go through `p` where lines went: not into the
    /// part by more than `most`, nor nearer to the faces to avoid than they
    /// allow.
    fn takes_an_arc(&self, p: P3, most: f64) -> bool {
        !self.digs(p, most) && !self.keeps_off(xy(p), p[2])
    }

    /// How low the tip may go at `p` beside a wall the passes are drawn on
    /// within `most`: where the cutter rests, but no higher than on what one
    /// slimmer by that much touches there, up to that far into a wall
    /// steeper than some 80 degrees. It would jump to the wall's top and off
    /// again from one point to the next. And where the slimmer one rests.
    fn rest_by_wall(&self, p: P2, most: f64) -> (f64, f64) {
        let Some(slim) = self.surface.drop_cutter(&self.grown.grown(-most), p) else {
            return (f64::NEG_INFINITY, f64::NEG_INFINITY);
        };
        let up = (1.0 / slim.normal[2].max(1e-3) - 1.0).min(5.0) * most;
        let rest = (self.surface.drop_cutter(&self.grown, p)).map_or(slim.z, |c| c.z);
        (rest.min(slim.z + up) + self.lift, slim.z + self.lift)
    }

    /// Whether the tool gets straight from `a` to `b` without going into the
    /// part by more than `most`.
    fn goes(&self, a: P3, b: P3, most: f64) -> bool {
        /// How far apart it is looked at (mm).
        const SEEN: f64 = 0.05;
        let n = (dist3(a, b) / SEEN).ceil().max(1.0);
        (1..=n as usize).all(|k| {
            let t = k as f64 / n;
            let p = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
            !self.digs(p, most)
        })
    }

    /// `points` with the way between them up and over what stands in it by
    /// more than `most`.
    fn over_all(&self, points: &[P3], most: f64) -> Vec<P3> {
        let mut out = Vec::with_capacity(points.len());
        out.extend(points.first());
        for w in points.windows(2) {
            self.up_and_over(w[0], w[1], most, &mut out);
        }
        out
    }

    /// The way from `a` to `b`: straight, else in halves over the surface;
    /// where that jumps, at a wall, up before going across and down after.
    fn up_and_over(&self, a: P3, b: P3, most: f64, out: &mut Vec<P3>) {
        /// Where the way over a wall is no more halved (mm).
        const SHORT: f64 = 0.02;
        if self.goes(a, b, most) {
            out.push(b);
            return;
        }
        if dist2(xy(a), xy(b)) <= SHORT {
            out.push(if b[2] > a[2] {
                [a[0], a[1], b[2]]
            } else {
                [b[0], b[1], a[2]]
            });
            out.push(b);
            return;
        }
        let mut middle: P3 = std::array::from_fn(|i| (a[i] + b[i]) / 2.0);
        if let Some(c) = self.surface.drop_cutter(&self.grown, xy(middle)) {
            middle[2] = middle[2].max(c.z + self.lift);
        }
        self.up_and_over(a, middle, most, out);
        self.up_and_over(middle, b, most, out);
    }

    /// Whether the cutter at `p` rests above `z`.
    fn blocked(&self, p: P2, z: f64) -> bool {
        self.surface
            .rests_above(&self.grown, p, z + HAIR - self.lift)
    }
}

/// A stretch of a pass: a row's from one end to the other, or a level's.
#[derive(Clone, Debug, PartialEq)]
struct Cut {
    points: Vec<P3>,
    closed: bool,
    /// The row, or the level from the top.
    at: usize,
}

/// The path being made: cuts, the ways between them and the lifts.
struct Maker<'a> {
    b: PathBuilder,
    ground: &'a Ground<'a>,
    heights: Heights,
    cutting: &'a Cutting,
    no_engagement_feed: f64,
    /// The feed where nothing can stand in the way.
    fast_feed: f64,
    tolerance: f64,
    been: Been,
    /// The least height of a way across; any when none.
    lowest_way: f64,
    lifts: usize,
    low_lifts: usize,
    /// The radius the tool comes to a cut with and leaves it.
    round: f64,
    /// How it leaves the cut it is on.
    off: Vec<P3>,
    /// Where the tool's center may go; anywhere when none.
    area: Option<&'a Area>,
}

/// How the tool leaves a cut, or comes to it: the way the cut goes there
/// and the way off the part, square to it.
#[derive(Clone, Copy, Debug)]
struct Leave {
    along: P3,
    off: P3,
}

impl Leave {
    /// Along a level at `heading`, the part on the side the direction
    /// says.
    fn level(heading: P2, direction: Direction) -> Leave {
        let side = if direction == Direction::Climb {
            1.0
        } else {
            -1.0
        };
        Leave {
            along: [heading[0], heading[1], 0.0],
            off: [-heading[1] * side, heading[0] * side, 0.0],
        }
    }
}

impl Maker<'_> {
    /// Up, over and down at the plunge feed to `to`, into the cut that
    /// begins there by `way`, its points from there back.
    fn lift_to(&mut self, to: P3, way: &[P3]) {
        self.leave();
        let down = way.last().copied().unwrap_or(to);
        let at = xy(down);
        self.been.follow(self.b.moves());
        if let Some((from, hop)) = self.low_way(down) {
            self.low_lifts += 1;
            self.b.line([from[0], from[1], hop.z], self.fast_feed);
            for (p, clear) in hop.way {
                let feed = if clear {
                    self.fast_feed
                } else {
                    self.cutting.feed
                };
                self.b.line([p[0], p[1], hop.z], feed);
            }
        } else {
            if self.b.at().is_none() {
                travel(&mut self.b, at, self.heights.clearance);
            } else {
                self.lifts += 1;
            }
            travel(&mut self.b, at, self.heights.retract);
            // With a Feed Height under the place it is fed down all the way.
            if self.heights.approach() > down[2] {
                self.b.rapid([at[0], at[1], self.heights.approach()]);
            }
        }
        let free = self.been.free_to(down, self.ground.rest_at(at));
        if self.b.at().is_some_and(|p| free < p[2]) {
            self.b.line([at[0], at[1], free], self.fast_feed);
        }
        self.b.line(down, self.cutting.plunge_feed);
        for &p in way.iter().rev().skip(1) {
            self.b.line(p, self.cutting.feed);
        }
        if !way.is_empty() {
            self.b.line(to, self.cutting.feed);
        }
    }

    /// The low way from where the tool is to over `down`, and from where;
    /// none when it has to go up to the retract height: over ground not cut
    /// before, too near to the faces to avoid, or out of the boundary.
    fn low_way(&self, down: P3) -> Option<(P3, been::Hop)> {
        let from = self.b.at()?;
        let rest = |p: P2| self.ground.rest_at(p);
        let hop = (self.been).hop(from, down, rest, self.lowest_way, self.heights.retract)?;
        self.keeps_to_its_ground(xy(from), xy(down), hop.z)
            .then_some((from, hop))
    }

    /// Whether the straight way from `a` to `b` at `z` keeps off the faces
    /// to avoid and inside the boundary. The ground cut does not say: a
    /// clamp may stand in the tool's rim there as the next pass's stock may.
    fn keeps_to_its_ground(&self, a: P2, b: P2, z: f64) -> bool {
        let step = (self.ground.grown.radius / 16.0).clamp(1e-3, 0.25);
        let n = ((dist2(a, b) / step).ceil() as usize).max(1);
        (0..=n).all(|k| {
            let t = k as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            !self.ground.keeps_off(p, z)
                && self
                    .area
                    .is_none_or(|area| area.almost(p, scallop::OUTSIDE))
        })
    }

    /// About how long (min) it takes to lift and come down again at `to`.
    fn lift_time(&mut self, to: P3) -> f64 {
        self.been.follow(self.b.moves());
        let Some(from) = self.b.at() else {
            return 0.0;
        };
        match self.low_way(to) {
            Some((_, hop)) => {
                (hop.z - from[2] + dist2(xy(from), xy(to))) / self.fast_feed
                    + (hop.z - to[2]) / self.cutting.plunge_feed
            }
            None => {
                2.0 * (self.heights.retract - from[2]) / RAPID
                    + (self.heights.approach() - from[2]) / self.cutting.plunge_feed
            }
        }
    }

    /// Round off the part, where the cut just made ends.
    fn leave(&mut self) {
        for p in std::mem::take(&mut self.off) {
            self.b.line(p, self.cutting.feed);
        }
    }

    /// A quarter circle from `p` on off the part, ahead (1) or behind it
    /// (-1); none where it would touch the part.
    fn quarter(&self, p: P3, l: Leave, ahead: f64) -> Option<Vec<P3>> {
        const PIECES: usize = 6;
        let way = (1..=PIECES)
            .map(|k| {
                let (sin, cos) = (std::f64::consts::FRAC_PI_2 * k as f64 / PIECES as f64).sin_cos();
                std::array::from_fn(|i| {
                    p[i] + self.round * (ahead * sin * l.along[i] + (1.0 - cos) * l.off[i])
                })
            })
            .collect();
        self.clear(p, way)
    }

    /// A way in or out as it is, from `p` on; none when it goes into the
    /// part, outside the boundary or too high up.
    fn clear(&self, p: P3, way: Vec<P3>) -> Option<Vec<P3>> {
        let fits = |&q: &P3| {
            self.area.is_none_or(|a| a.contains(xy(q)))
                && q[2] < self.heights.approach()
                && !self.ground.blocked(xy(q), q[2] + self.tolerance)
                && !self.ground.keeps_off(xy(q), q[2])
        };
        (self.round > 0.0 && way.iter().all(fits) && self.goes_all(p, &way)).then_some(way)
    }

    /// Whether it gets from `a` on through all of `points`.
    fn goes_all(&self, a: P3, points: &[P3]) -> bool {
        points
            .iter()
            .try_fold(a, |at, &p| {
                self.ground.goes(at, p, self.tolerance).then_some(p)
            })
            .is_some()
    }

    /// The way off the surface from `end` along `points`, a loop's own on
    /// from where the cut ends (or back from where it begins): a quarter
    /// circle up.
    fn off_surface(&self, end: P3, points: &[P2]) -> Option<Vec<P3>> {
        let mut way = Vec::with_capacity(points.len());
        let (mut gone, mut before) = (0.0, *points.first()?);
        for &p in points {
            gone += dist2(before, p);
            before = p;
            let part = (gone / self.round).min(1.0);
            let c = self.ground.surface.drop_cutter(&self.ground.grown, p)?;
            let z = (c.z + self.ground.lift).max(self.ground.bottom);
            way.push([
                p[0],
                p[1],
                z + self.round * (1.0 - (1.0 - part * part).sqrt()),
            ]);
        }
        // Along the loop it is inside the boundary as the passes are.
        let inside = way.iter().all(|&q| {
            q[2] < self.heights.approach()
                && !self.ground.blocked(xy(q), q[2] + self.tolerance)
                && !self.ground.keeps_off(xy(q), q[2])
        });
        (self.round > 0.0 && inside && self.goes_all(end, &way)).then_some(way)
    }

    /// Along the surface at `p` on the way to `next`: off it is square to
    /// what the tool rests on.
    fn on_surface(&self, p: P3, next: P3) -> Option<Leave> {
        let long = dist3(p, next);
        if long <= 1e-9 {
            return None;
        }
        let along: P3 = std::array::from_fn(|i| (next[i] - p[i]) / long);
        let n = self
            .ground
            .surface
            .drop_cutter(&self.ground.grown, xy(p))
            .map_or([0.0, 0.0, 1.0], |c| c.normal);
        let dot: f64 = (0..3).map(|i| n[i] * along[i]).sum();
        let off: P3 = std::array::from_fn(|i| n[i] - dot * along[i]);
        let size = dist3(off, [0.0; 3]);
        (size > 1e-6).then(|| Leave {
            along,
            off: off.map(|v| v / size),
        })
    }

    /// Over the surface along `points`, begun over the retract height or
    /// by `way` from where the tool is; `ends` the ways in and out, square
    /// to the surface when none.
    fn over_surface(&mut self, points: &[P3], way: Option<Vec<P3>>, ends: Option<[Vec<P3>; 2]>) {
        let n = points.len();
        if n < 2 {
            return;
        }
        let [into, off] = ends.unwrap_or_else(|| {
            let quarter = |a: P3, b: P3| {
                self.on_surface(a, b)
                    .and_then(|l| self.quarter(a, l, -1.0))
                    .unwrap_or_default()
            };
            [
                quarter(points[0], points[1]),
                quarter(points[n - 1], points[n - 2]),
            ]
        });
        match way {
            Some(way) => self.along(&way, LINK_FALL),
            None => self.lift_to(points[0], &into),
        }
        self.along(&points[1..], ROW_FALL);
        self.off = off;
    }

    /// Along `points` from where the tool is, a fall steeper than `fall` at
    /// the plunge feed.
    fn along(&mut self, points: &[P3], fall: f64) {
        for &p in points {
            let steep = self
                .b
                .at()
                .is_some_and(|a| a[2] - p[2] > fall * dist2(xy(a), xy(p)) + 1e-9);
            let feed = if steep {
                self.cutting.plunge_feed.min(self.cutting.feed)
            } else {
                self.cutting.feed
            };
            self.b.line(p, feed);
        }
    }

    /// The way from `a` down to `b`, straight or over the surface where it
    /// stands in the way; without `a`. None when it comes too near to the
    /// faces to avoid.
    fn slide(&self, a: P3, b: P3) -> Option<Vec<P3>> {
        let d = dist2(xy(a), xy(b));
        let step = (self.ground.grown.radius / 16.0).clamp(1e-3, 0.25);
        let n = ((d / step).ceil() as usize).max(1);
        let mut out = vec![a];
        for i in 1..n {
            let t = i as f64 / n as f64;
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let line = a[2] + (b[2] - a[2]) * t;
            let rest = self
                .ground
                .surface
                .drop_cutter(&self.ground.grown, p)
                .map_or(f64::NEG_INFINITY, |c| c.z + self.ground.lift);
            let z = line.max(rest);
            if self.ground.keeps_off(p, z) {
                return None;
            }
            out.push([p[0], p[1], z]);
        }
        out.push(b);
        let kept = thinned(&out, self.tolerance / 2.0);
        let over = self.ground.over_all(&kept, self.tolerance);
        Some(over[1..].to_vec())
    }
}

/// The points of a line that draw it within `tolerance`.
fn thinned(points: &[P3], tolerance: f64) -> Vec<P3> {
    simplified_by(points.len(), tolerance, |k, a, b| {
        off_line(points[k], points[a], points[b])
    })
    .into_iter()
    .map(|k| points[k])
    .collect()
}

/// Marks the short gaps between kept points too, where all of a gap `joins`:
/// at most `most` long, `place` where the points are.
fn bridge(
    keep: &mut [bool],
    closed: bool,
    most: f64,
    place: impl Fn(usize) -> P3,
    joins: impl Fn(usize) -> bool,
) {
    let n = keep.len();
    let kept: Vec<usize> = (0..n).filter(|&k| keep[k]).collect();
    let (Some(&first), Some(&last)) = (kept.first(), kept.last()) else {
        return;
    };
    let mut gaps: Vec<(usize, usize)> = kept.windows(2).map(|w| (w[0], w[1])).collect();
    if closed {
        gaps.push((last, first + n));
    }
    for (a, b) in gaps {
        if b <= a + 1 {
            continue;
        }
        let mut long = 0.0;
        for k in a..b {
            long += dist3(place(k % n), place((k + 1) % n));
            if long > most {
                break;
            }
        }
        if long <= most && (a + 1..b).all(|k| joins(k % n)) {
            for k in a + 1..b {
                keep[k % n] = true;
            }
        }
    }
}

/// Keeps the places at the `foot` of a low step too, where they go on from
/// others that are kept or are `long` by themselves: not worth a way there
/// else.
fn add_foot(keep: &mut [bool], foot: &[bool], points: &[P2], closed: bool, long: f64) {
    let n = keep.len();
    let start = (foot.iter().position(|&f| !f)).filter(|_| closed);
    let order: Vec<usize> = (0..n).map(|k| (start.unwrap_or(0) + k) % n).collect();
    for run in order.chunk_by(|&a, &b| foot[a] == foot[b]) {
        let length: f64 = (run.windows(2))
            .map(|w| dist2(points[w[0]], points[w[1]]))
            .sum();
        if foot[run[0]] && (length >= long || run.iter().any(|&k| keep[k])) {
            run.iter().for_each(|&k| keep[k] = true);
        }
    }
}

/// The rows of the shallow ground: each row's stretches, all in the same
/// direction.
fn rows_of(
    op: &SlopeOp,
    boundary: &Region,
    ground: &Ground,
    probe: &Probe,
    stepover: f64,
    most: f64,
) -> Result<Vec<Vec<Cut>>, CamError> {
    let tolerance = probe.tolerance;
    let (sin, cos) = op.angle.to_radians().sin_cos();
    let to_pass = |p: P2| [p[0] * cos + p[1] * sin, -p[0] * sin + p[1] * cos];
    let to_xy = |t: f64, v: f64| [t * cos - v * sin, t * sin + v * cos];
    let polygons: Vec<Vec<P2>> = std::iter::once(&boundary.outer)
        .chain(&boundary.islands)
        .map(|c| {
            polygon(c, tolerance / 10.0)
                .into_iter()
                .map(to_pass)
                .collect()
        })
        .collect();
    let (vmin, vmax) = polygons
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p[1]), hi.max(p[1]))
        });
    let count = ((vmax - vmin) / stepover - 1e-9).ceil().max(1.0);
    if count.is_nan() || count > 100_000.0 {
        return Err(CamError::new("The boundary is too wide for the stepover."));
    }
    let count = count as usize;
    let edge = 1e-9_f64.min((vmax - vmin) / 4.0);
    spread(count + 1, |k| {
        let v = vmin + (vmax - vmin) * k as f64 / count as f64;
        let mut out = Vec::new();
        for (t0, t1) in stretches(&polygons, v.clamp(vmin + edge, vmax - edge)) {
            let mut points = probe.profile(to_xy(t0, v), to_xy(t1, v));
            let mut keep: Vec<bool> = points.iter().map(|p| p.keep).collect();
            bridge(
                &mut keep,
                false,
                most,
                |k| [points[k].xy[0], points[k].xy[1], points[k].z],
                |k| ground.row_joins(points[k].xy, points[k].z),
            );
            for (p, keep) in points.iter_mut().zip(keep) {
                p.keep = keep;
            }
            for run in runs(&points, tolerance) {
                let points: Vec<P3> = run.iter().map(|p| [p.xy[0], p.xy[1], p.z]).collect();
                let points = ground.over_all(&points, tolerance);
                if length(&points) >= stepover / 2.0 {
                    out.push(Cut {
                        points,
                        closed: false,
                        at: k,
                    });
                }
            }
        }
        out
    })
}

/// The way along the surface from `from` to `to`, at most `reach` apart,
/// all of it on ground the shallow passes cut.
fn link(probe: &Probe, area: &Area, from: P3, to: P3, reach: f64) -> Option<Vec<P3>> {
    if dist2(xy(from), xy(to)) > reach {
        return None;
    }
    let way = probe.profile(xy(from), xy(to));
    // The tool rests at `from` now, not above it on a wall.
    let there = |p: Option<&super::raster::Point>, at: P3| {
        p.is_some_and(|p| (p.z - at[2]).abs() <= 2.0 * probe.tolerance)
    };
    if !there(way.first(), from) || !there(way.last(), to) {
        return None;
    }
    // Rows end on the area's edge: the way from one to the next runs along it.
    let inside = way
        .iter()
        .all(|p| p.keep && area.almost(p.xy, probe.tolerance / 10.0));
    inside.then(|| {
        let points: Vec<P3> = way.iter().map(|p| [p.xy[0], p.xy[1], p.z]).collect();
        thinned(&points, probe.tolerance / 2.0)[1..].to_vec()
    })
}

/// A run of loops over the surface: its points, and the ways in (from its
/// first point back) and out.
struct Strip {
    points: Vec<P3>,
    into: Vec<P2>,
    off: Vec<P2>,
}

/// The runs of loops, followed over the surface, by the piece of ground
/// each is on: with the height of the highest place of it.
fn strips(
    runs: Vec<Run>,
    ground: &Ground,
    probe: &Probe,
) -> Result<Vec<(f64, Vec<Strip>)>, CamError> {
    /// The pieces of a run followed at a time.
    const PIECES: usize = 64;
    let kept: Vec<Vec<P2>> = runs
        .iter()
        .map(|run| {
            simplified(&run.points, probe.tolerance / 2.0)
                .into_iter()
                .map(|i| run.points[i])
                .collect()
        })
        .collect();
    let parts: Vec<(usize, usize)> = kept
        .iter()
        .enumerate()
        .flat_map(|(r, k)| (0..(k.len() - 1).div_ceil(PIECES)).map(move |c| (r, c * PIECES)))
        .collect();
    let followed = spread(parts.len(), |i| {
        let (r, from) = parts[i];
        let part = &kept[r][from..(from + PIECES + 1).min(kept[r].len())];
        let mut points: Vec<P3> = Vec::new();
        for w in part.windows(2) {
            let way = probe.profile(w[0], w[1]);
            let skip = usize::from(!points.is_empty());
            points.extend(way.iter().skip(skip).map(|p| [p.xy[0], p.xy[1], p.z]));
        }
        ground.over_all(&thinned(&points, probe.tolerance / 2.0), probe.tolerance)
    })?;
    let mut whole: Vec<Vec<P3>> = vec![Vec::new(); runs.len()];
    for ((r, _), piece) in parts.into_iter().zip(followed) {
        let skip = usize::from(!whole[r].is_empty());
        whole[r].extend(piece.into_iter().skip(skip));
    }
    let mut out: Vec<(usize, f64, Vec<Strip>)> = Vec::new();
    for (run, points) in runs.into_iter().zip(whole) {
        let top = points.iter().fold(f64::NEG_INFINITY, |m, p| m.max(p[2]));
        if out.last().is_none_or(|o| o.0 != run.patch) {
            out.push((run.patch, f64::NEG_INFINITY, Vec::new()));
        }
        if let Some((_, highest, strips)) = out.last_mut() {
            *highest = highest.max(top);
            strips.push(Strip {
                points,
                into: run.into.into_iter().rev().collect(),
                off: run.off,
            });
        }
    }
    Ok(out.into_iter().map(|(_, top, s)| (top, s)).collect())
}

/// Cuts the loops of one piece of the shallow ground; leaves off at a
/// Cancel.
fn cut_strips(maker: &mut Maker, strips: &[Strip], probe: &Probe, area: &Area, reach: f64) {
    for strip in strips {
        if stop::asked() {
            return;
        }
        let (Some(&first), Some(&last)) = (strip.points.first(), strip.points.last()) else {
            continue;
        };
        let way = maker
            .b
            .at()
            .and_then(|at| link(probe, area, at, first, reach));
        let ends = [(first, &strip.into), (last, &strip.off)]
            .map(|(end, way)| maker.off_surface(end, way).unwrap_or_default());
        maker.over_surface(&strip.points, way, Some(ends));
    }
}

/// Cuts the rows, an area at a time (see the module documentation); leaves
/// off at a Cancel.
fn cut_rows(maker: &mut Maker, rows: Vec<Vec<Cut>>, probe: &Probe, area: &Area, reach: f64) {
    let mut rows: Vec<Vec<Option<Cut>>> = rows
        .into_iter()
        .map(|r| r.into_iter().map(Some).collect())
        .collect();
    let mut left: usize = rows.iter().map(Vec::len).sum();
    let mut row: Option<usize> = None;
    while left > 0 && !stop::asked() {
        let here = maker.b.at();
        // The nearest end of a row beside this one that can be reached.
        let mut next: Option<(usize, usize, bool, Option<Vec<P3>>)> = None;
        if let (Some(k), Some(at)) = (row, here) {
            for beside in [Some(k + 1), k.checked_sub(1)].into_iter().flatten() {
                let mut ends: Vec<(f64, usize, bool, P3)> = Vec::new();
                for (i, cut) in rows.get(beside).into_iter().flatten().enumerate() {
                    let Some(cut) = cut else { continue };
                    let (first, last) = (cut.points[0], cut.points[cut.points.len() - 1]);
                    ends.push((dist3(at, first), i, false, first));
                    ends.push((dist3(at, last), i, true, last));
                }
                ends.sort_by(|a, b| a.0.total_cmp(&b.0));
                next = ends
                    .into_iter()
                    .take_while(|e| e.0 <= 2.0 * reach)
                    .find_map(|(_, i, back, to)| {
                        link(probe, area, at, to, reach).map(|way| (beside, i, back, Some(way)))
                    });
                if next.is_some() {
                    break;
                }
            }
        }
        // Else the nearest end left at an edge of what is left: a stretch
        // without one before it to come from, so that an area is cut from
        // one side to the other.
        if next.is_none() {
            let mut best = f64::INFINITY;
            for (k, r) in rows.iter().enumerate() {
                for (i, cut) in r.iter().enumerate() {
                    let Some(cut) = cut else { continue };
                    let (first, last) = (cut.points[0], cut.points[cut.points.len() - 1]);
                    let touches = |other: Option<&Vec<Option<Cut>>>| {
                        other.into_iter().flatten().flatten().any(|o| {
                            let (a, b) = (o.points[0], o.points[o.points.len() - 1]);
                            [
                                dist3(a, first),
                                dist3(b, last),
                                dist3(a, last),
                                dist3(b, first),
                            ]
                            .into_iter()
                            .any(|d| d <= reach)
                        })
                    };
                    let inner = touches(k.checked_sub(1).and_then(|b| rows.get(b)))
                        && touches(rows.get(k + 1));
                    for (back, end) in [(false, first), (true, last)] {
                        let away = here.map_or(0.0, |h| dist2(xy(h), xy(end)));
                        let cost = away + if inner { 1e6 } else { 0.0 };
                        if cost < best {
                            best = cost;
                            next = Some((k, i, back, None));
                        }
                    }
                }
            }
        }
        let Some((k, i, back, way)) = next else {
            return;
        };
        let Some(mut cut) = rows[k][i].take() else {
            return;
        };
        left -= 1;
        if back {
            cut.points.reverse();
        }
        maker.over_surface(&cut.points, way, None);
        row = Some(k);
    }
}

/// The levels of the walls, highest first: each level's loops and
/// stretches, the way they are cut.
#[allow(clippy::too_many_arguments)]
fn levels_of(
    op: &SlopeOp,
    ground: &Ground,
    grid: &Grid,
    area: Option<&Area>,
    levels: &[f64],
    feet: &[f64],
    most: f64,
    tolerance: f64,
) -> Result<Vec<Cut>, CamError> {
    let precision = tolerance / 100.0;
    // Crumbs of levels are not worth a lift: shorter than half the overlap
    // three passes make, however far a larger one runs on.
    let least = ground.overlap.min(OVERLAP_STEPS * ground.join) / 2.0;
    // Where the tool rests on the nodes the levels are drawn between.
    let rests: Vec<f64> = if *grid == ground.grid {
        ground.rests.clone()
    } else {
        let rows = spread(grid.ny, |j| {
            (0..grid.nx)
                .map(|i| {
                    let contact = ground.surface.drop_cutter(&ground.grown, grid.node(i, j));
                    contact.map_or(f64::NEG_INFINITY, |c| c.z + ground.lift)
                })
                .collect::<Vec<f64>>()
        })?;
        rows.into_iter().flatten().collect()
    };
    let per_level: Vec<Vec<Cut>> = spread(levels.len(), |at| {
        let z = levels[at];
        let foot = feet.iter().any(|f| (f - z).abs() < 1e-3);
        let blocked: Vec<bool> = rests.iter().map(|&r| r > z + HAIR).collect();
        let test = |p: P2| ground.blocked(p, z);
        let mut out = Vec::new();
        for chain in free_chains(grid, &blocked, &test, precision) {
            let cut = |foot: bool| -> Vec<bool> {
                (chain.points.iter().zip(&chain.inner))
                    .map(|(&p, &inner)| {
                        area.is_none_or(|a| a.contains(p)) && ground.level_cuts(p, inner, z, foot)
                    })
                    .collect()
            };
            let mut keep = cut(false);
            if foot {
                let long = 2.0 * ground.grown.radius;
                add_foot(&mut keep, &cut(true), &chain.points, chain.closed, long);
            }
            bridge(
                &mut keep,
                chain.closed,
                most,
                |k| [chain.points[k][0], chain.points[k][1], z],
                |k| {
                    let p = chain.points[k];
                    area.is_none_or(|a| a.contains(p))
                        && ground.near(&ground.joins().to_steep, p, z, ground.join)
                        && !ground.keeps_off(p, z)
                },
            );
            for piece in pieces_of(&chain.points, &keep, chain.closed) {
                let kept = if piece.closed {
                    simplified_loop(&piece.points, tolerance)
                } else {
                    simplified(&piece.points, tolerance)
                };
                let mut points: Vec<P3> = kept
                    .into_iter()
                    .map(|i| [piece.points[i][0], piece.points[i][1], z])
                    .collect();
                if op.direction == Direction::Conventional {
                    points.reverse();
                }
                if points.len() >= 2 && length(&points) >= least {
                    out.push(Cut {
                        points,
                        closed: piece.closed,
                        at,
                    });
                }
            }
        }
        out
    })?;
    Ok(per_level.into_iter().flatten().collect())
}

/// The passes of a piece of the shallow ground, or of all of it.
enum Shallow {
    Strips(Vec<Strip>),
    Rows(Vec<Vec<Cut>>),
}

/// The toolpath of a slope finishing.
pub fn slope_finish(op: &SlopeOp, surface: &Surface, tool: &Tool) -> Result<SlopePath, CamError> {
    slope_finish_clear_of(op, surface, tool, None)
}

/// The toolpath of a slope finishing, clear of the faces to `avoid`.
pub fn slope_finish_clear_of(
    op: &SlopeOp,
    surface: &Surface,
    tool: &Tool,
    avoid: Option<Avoid>,
) -> Result<SlopePath, CamError> {
    let cutter = SurfaceCutter::of_tool(tool)?.under_shank_of(tool);
    op.cutting.validate().map_err(CamError::new)?;
    op.heights.validate(op.top)?;
    let SlopeSpacing {
        stepover,
        step_down,
    } = op.spacing(tool)?;
    if op.top - op.bottom > MOST_LEVELS * step_down {
        return Err(CamError::new(
            "The step down is too small for the depth: set a larger one.",
        ));
    }
    let mut levels = Depths {
        top: op.top,
        bottom: op.bottom,
        step_down,
    }
    .levels()?;
    let tolerance = op.tolerance.unwrap_or(TOLERANCE);
    check_surface_op(surface, tolerance, op.stock_to_leave, op.heights.retract)?;
    if !op.angle.is_finite() {
        return Err(CamError::new("The angle must be a number."));
    }
    let split = op.split_angle();
    let slopes = op.slope_range()?;
    let spacings = SlopeSpacing {
        stepover,
        step_down,
    };
    let spacing = op.along(spacings);
    let overlap = op.overlap_for(spacings);
    if !(overlap.is_finite() && overlap >= 0.0) {
        return Err(CamError::new("The overlap must be zero or more."));
    }
    let no_engagement_feed = op.no_engagement_feed.unwrap_or(op.cutting.feed);
    if !(no_engagement_feed.is_finite() && no_engagement_feed > 0.0) {
        return Err(CamError::new("The feeds must be more than zero."));
    }
    let lift = op.stock_to_leave;
    let grown = cutter.grown(lift);
    let kept_off = match avoid {
        Some(a) if !(a.clearance.is_finite() && a.clearance >= 0.0) => {
            return Err(CamError::new("The clearance must be zero or more."));
        }
        Some(a) => {
            let off = a.clearance.max(lift) + OFF;
            // The rapids across go at the retract height, over these faces
            // too: those of a clamp may stand higher than the part.
            if a.faces.bounds().1[2] + off >= op.heights.retract - 1e-9 {
                return Err(CamError::new(
                    "The faces to avoid reach up to the retract height with their clearance: raise it above them.",
                ));
            }
            Some(KeptOff {
                faces: a.faces,
                grown: cutter.grown(off),
                off,
            })
        }
        None => None,
    };
    let (smin, smax) = surface.bounds();
    let mut min = [smin[0] - grown.radius, smin[1] - grown.radius];
    let mut max = [smax[0] + grown.radius, smax[1] + grown.radius];
    let boundary = match &op.boundary {
        Some(region) => {
            region.validate().map_err(CamError::new)?;
            region.clone()
        }
        None => Region::new(Contour::rectangle(min, max), Vec::new()),
    };
    let area = Area::of_region(&boundary);
    let h = grid_step(grown.radius, tolerance);
    if let Some((lo, hi)) = area.bounds() {
        // Beyond the boundary only what the overlap reaches.
        let more = overlap + 4.0 * h;
        for k in 0..2 {
            min[k] = min[k].max(lo[k] - more);
            max[k] = max[k].min(hi[k] + more);
        }
    }
    if min[0] >= max[0] || min[1] >= max[1] {
        return Err(CamError::nothing("The boundary is not over the bodies."));
    }
    // The loops need a few nodes from one to the next; a large part at a
    // fine stepover gets what there is room for.
    let coarse = Grid::covering(min, max, h)?;
    let mut grid = coarse;
    if op.shallow == ShallowPasses::Scallop {
        const MOST: f64 = 6e6;
        let fits = ((max[0] - min[0]) * (max[1] - min[1]) / MOST).sqrt();
        if op.areas != SlopeAreas::Steep && fits > MOST_IN_A_CELL * stepover {
            return Err(CamError::new(TOO_FINE));
        }
        let fine = (stepover / 2.5).max(fits);
        if fine < h {
            grid = Grid::covering(min, max, fine)?;
        }
    }
    let floors = surface.level_areas();
    let kept: Vec<f64> = kept_off
        .iter()
        .flat_map(|k| {
            let above = k.off + HAIR;
            k.faces.level_areas().into_iter().map(move |a| a.z + above)
        })
        .collect();
    let feet: Vec<f64> = floors.iter().map(|a| a.z + lift).collect();
    for z in feet.iter().copied().chain(kept) {
        if z > op.bottom + 1e-3 && z < op.top - 1e-3 && levels.iter().all(|l| (l - z).abs() > 1e-3)
        {
            levels.push(z);
        }
    }
    levels.sort_by(|a, b| b.total_cmp(a));
    let ground = Ground::new(
        surface,
        grown,
        lift,
        kept_off,
        op.bottom,
        split,
        slopes,
        !op.floors,
        overlap,
        op.areas == SlopeAreas::Steep,
        spacing,
        op.contact_only.then_some(spacings),
        op.boundary.is_some().then_some(&area),
        grid,
    )?;
    let within = |p: P2, z: f64, c: Option<&Contact>| ground.row_cuts(p, z, c);
    let probe = Probe {
        surface,
        cutter: grown,
        lift,
        floor: op.bottom,
        max_slope: None,
        within: Some(&within),
        tolerance,
        spacing: (cutter.radius / 4.0).clamp(1e-3, 1.0),
    };
    let joins =
        |p: P2, z: f64, c: Option<&Contact>| ground.row_cuts(p, z, c) || ground.row_joins(p, z);
    let links = Probe {
        within: Some(&joins),
        ..probe
    };
    let most = 4.0 * tool.diameter;
    let picked = op.boundary.is_some().then_some(&area);
    // The pieces of shallow ground still to be cut, each with its top.
    let mut shallow: Vec<(f64, Shallow)> = match op.shallow {
        _ if op.areas == SlopeAreas::Steep => Vec::new(),
        ShallowPasses::Scallop => {
            let runs = Rings::new(&ground, picked, stepover)?.passes(Joining {
                direction: op.direction,
                walk: WALK * tool.diameter,
                round: ROUND_IN * tool.diameter,
                spiral: op.spiral_shallow,
            })?;
            strips(runs, &ground, &probe)?
                .into_iter()
                .map(|(top, s)| (top, Shallow::Strips(s)))
                .collect()
        }
        ShallowPasses::Parallel => {
            let rows = rows_of(op, &boundary, &ground, &probe, stepover, most)?;
            let points = rows.iter().flatten().flat_map(|c| &c.points);
            let top = points.fold(f64::NEG_INFINITY, |m, p| m.max(p[2]));
            vec![(top, Shallow::Rows(rows))]
        }
    };
    let cuts = if op.areas == SlopeAreas::Shallow {
        Vec::new()
    } else {
        levels_of(
            op, &ground, &coarse, picked, &levels, &feet, most, tolerance,
        )?
    };
    let mut walls = Walls::new(op, cuts, step_down, tool.diameter);
    let mut maker = Maker {
        b: PathBuilder::new(),
        ground: &ground,
        heights: op.heights,
        cutting: &op.cutting,
        no_engagement_feed,
        fast_feed: (op.no_engagement_feed.or(op.fast_feed))
            .map_or(op.cutting.feed, |f| f.max(op.cutting.feed)),
        tolerance,
        been: Been::new(
            Cutter::of(tool),
            min.map(|v| v - tool.radius()),
            max.map(|v| v + tool.radius()),
            stepover,
        ),
        lowest_way: op.lowest_way.unwrap_or(f64::NEG_INFINITY),
        lifts: 0,
        low_lifts: 0,
        round: ROUND_IN * tool.diameter,
        off: Vec::new(),
        area: picked,
    };
    let reach = 2.0 * tool.diameter;
    loop {
        stop::check()?;
        // The highest piece of shallow ground, or just the next one.
        let next = match op.order {
            SlopeOrder::TopFirst => (0..shallow.len()).rev().max_by(|&a, &b| {
                let (a, b) = (shallow[a].0, shallow[b].0);
                a.total_cmp(&b)
            }),
            _ => (!shallow.is_empty()).then_some(0),
        };
        let wall = match (op.order, walls.top(), next) {
            (_, None, _) => false,
            (_, _, None) | (SlopeOrder::SteepFirst, ..) => true,
            (SlopeOrder::ShallowFirst, ..) => false,
            (SlopeOrder::TopFirst, Some(top), Some(k)) => top >= shallow[k].0 - step_down,
        };
        if wall {
            if !walls.cut_one(&mut maker) {
                break;
            }
            continue;
        }
        let Some(k) = next else { break };
        match shallow.remove(k).1 {
            Shallow::Strips(s) => cut_strips(&mut maker, &s, &links, &area, reach),
            Shallow::Rows(rows) => cut_rows(&mut maker, rows, &links, &area, reach),
        }
    }
    stop::check()?;
    maker.leave();
    let floors_left = !op.floors && ground.sides.contains(&Side::Floor);
    let Some(end) = maker.b.at() else {
        return Err(CamError::nothing(if floors_left {
            "Only flat areas are left to cut here: finish them with Horizontal Finishing, or untick \
             Exclude Flat Areas."
        } else {
            "The slope finishing has nothing to cut between its top and bottom."
        }));
    };
    maker.b.rapid([end[0], end[1], op.heights.clearance]);
    let mut toolpath = maker.b.finish();
    // (No farther off than by default: a shank in a deep wall's cut is let
    // rub no more than that.)
    toolpath.moves = with_arcs(
        toolpath.moves,
        op.cutting.feed,
        tolerance.min(TOLERANCE),
        |p| ground.takes_an_arc(p, tolerance),
    )?;
    Ok(SlopePath {
        lifts: maker.lifts,
        low_lifts: maker.low_lifts,
        floors_left,
        toolpath,
    })
}

#[cfg(test)]
#[path = "slope_tests.rs"]
mod tests;
