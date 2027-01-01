// SPDX-License-Identifier: MIT
//! The stock at any place of a program, forwards and backwards
//! (docs/cam.md "Simulation playback").
//!
//! [`Keyframes`] is the engine for any stock and any program: the program
//! cut once to its end, the stock kept as **keyframes** every `interval`
//! moves within a memory budget (twice as far apart, every other one
//! dropped, when it is full); a seek takes the nearest keyframe at or
//! before the place, or where the last seek ended when that is nearer, and
//! cuts forward. What a program is and how its moves cut its stock is a
//! [`Cuts`]: the milling programs' height map here ([`Playback`]), the
//! turned section in `turning::playback`; a mill-turn's stock is another
//! one, the engine the same.
//!
//! The milling moves are cut exactly as [`crate::stock::simulate`] cuts
//! them (the same start of each operation, the same
//! [`HeightMap::cut_move`]), so a seek gives the stock a straight run to
//! that place gives, to the bit.

use crate::program::Program;
use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak, mpsc};

use crate::stock::tiles::Tiles;
use crate::stock::{
    Cutter, Grid, HeightMap, NodeRows, RAPID_TOLERANCE, RapidCut, Removal, Search, cut_move_rows,
    rapid_cut_message, rapid_legs,
};
use crate::timeline::{MoveKind, kind_of};
use crate::toolpath::{Move, arc_sweep};

pub type P3 = [f64; 3];

/// A program's moves and how they cut its stock, for [`Keyframes`].
pub trait Cuts {
    /// The stock as cut.
    type Stock: Clone;
    /// A keyframe: the stock kept, without loss.
    type Frame;
    /// The moves of the program, in order.
    fn moves(&self) -> usize;
    /// Cuts the move `index` into `stock`, all of it.
    fn cut(&self, stock: &mut Self::Stock, index: usize);
    /// Cuts the first `fraction` (0 to 1) of the move `index`.
    fn cut_part(&self, stock: &mut Self::Stock, index: usize, fraction: f64);
    /// Where the tool's controlled point is `fraction` of the way through
    /// the move `index` (work coordinates).
    fn tip(&self, index: usize, fraction: f64) -> P3;
    fn freeze(&self, stock: &Self::Stock) -> Self::Frame;
    fn thaw(&self, frame: &Self::Frame, stock: &mut Self::Stock);
    /// The bytes `frames` take (what they share counted once).
    fn frames_bytes(&self, frames: &[(usize, Self::Frame)]) -> usize;
}

/// The player finds the tool's lowest over a node directly (simulation
/// S4d): what Simulate cuts to about 1e-12 mm, many times faster.
pub const PLAYER_SEARCH: Search = Search::Closed;

/// Maps with fewer nodes are cut on one thread (simulation S4d).
pub const PARALLEL_NODES: usize = 100_000;

/// The threads a playback cuts on: the processor's cores, at most 16
/// (`MITCAD_SIM_WORKERS` sets them, for measuring).
pub fn workers() -> usize {
    std::env::var("MITCAD_SIM_WORKERS")
        .ok()
        .and_then(|w| w.parse::<usize>().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
        .clamp(1, 16)
}

/// The first keyframes' spacing (moves) and the memory they may take.
pub const FIRST_INTERVAL: usize = 32;
pub const DEFAULT_BUDGET: usize = 256 * 1024 * 1024;

/// Why a playback was not built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stopped;

/// Keeps the keyframe `frame` after `done` moves; while `frames` take
/// more than `budget` bytes, twice as far apart (every other one dropped).
fn keep_frame<F>(
    frames: &mut Vec<(usize, F)>,
    interval: &mut usize,
    budget: usize,
    done: usize,
    frame: F,
    bytes: impl Fn(&[(usize, F)]) -> usize,
) {
    frames.push((done, frame));
    while bytes(frames) > budget && *interval < usize::MAX / 2 {
        *interval *= 2;
        let every = *interval;
        frames.retain(|(d, _)| d % every == 0);
    }
}

/// The stock of a program at any place: the engine (the module's
/// documentation).
#[derive(Clone, Debug)]
pub struct Keyframes<C: Cuts> {
    pub cuts: C,
    initial: C::Stock,
    /// (moves cut before it, the stock then)
    frames: Vec<(usize, C::Frame)>,
    interval: usize,
    budget: usize,
    /// The stock after `cursor_done` moves.
    cursor: C::Stock,
    cursor_done: usize,
    /// The stock at the end.
    pub end: C::Stock,
}

impl<C: Cuts> Keyframes<C> {
    /// Cuts the program out of `stock` to its end with `cut_counted` (which
    /// cuts the move as [`Cuts::cut`] does and notes what it finds),
    /// keeping keyframes within `budget` bytes; `progress(done, total)`
    /// after each move says whether to go on (false: stopped, nothing
    /// kept).
    pub fn build(
        cuts: C,
        stock: C::Stock,
        budget: usize,
        mut cut_counted: impl FnMut(&C, &mut C::Stock, usize),
        mut progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Self, Stopped> {
        let total = cuts.moves();
        let mut map = stock.clone();
        let mut keys = Keyframes {
            cuts,
            cursor: stock.clone(),
            end: stock.clone(),
            initial: stock,
            frames: Vec::new(),
            interval: FIRST_INTERVAL,
            budget,
            cursor_done: 0,
        };
        for index in 0..total {
            cut_counted(&keys.cuts, &mut map, index);
            let done = index + 1;
            if done % keys.interval == 0 && done < total {
                let frame = keys.cuts.freeze(&map);
                keys.keep(done, frame);
            }
            if !progress(done, total) {
                return Err(Stopped);
            }
        }
        keys.end = map;
        Ok(keys)
    }

    fn keep(&mut self, done: usize, frame: C::Frame) {
        let cuts = &self.cuts;
        keep_frame(
            &mut self.frames,
            &mut self.interval,
            self.budget,
            done,
            frame,
            |f| cuts.frames_bytes(f),
        );
    }

    /// Keyframes built elsewhere (the milling build's threads).
    fn assembled(
        cuts: C,
        initial: C::Stock,
        frames: Vec<(usize, C::Frame)>,
        interval: usize,
        budget: usize,
        end: C::Stock,
    ) -> Self {
        Keyframes {
            cuts,
            cursor: initial.clone(),
            initial,
            frames,
            interval,
            budget,
            cursor_done: 0,
            end,
        }
    }

    pub fn moves(&self) -> usize {
        self.cuts.moves()
    }

    /// The keyframes kept and how far apart (moves).
    pub fn keyframes(&self) -> (usize, usize) {
        (self.frames.len(), self.interval)
    }

    /// The bytes the keyframes take.
    pub fn keyframe_bytes(&self) -> usize {
        self.cuts.frames_bytes(&self.frames)
    }

    pub fn initial(&self) -> &C::Stock {
        &self.initial
    }

    /// The stock after `done` moves (all, when more).
    pub fn seek(&mut self, done: usize) -> &C::Stock {
        let done = done.min(self.moves());
        self.start_for(done);
        while self.cursor_done < done {
            self.cuts.cut(&mut self.cursor, self.cursor_done);
            self.cursor_done += 1;
        }
        &self.cursor
    }

    /// Puts the cursor at the nearest start at or before the place: a
    /// keyframe, the stock before the cut, or where it is when that is
    /// nearer. Whether it was moved.
    fn start_for(&mut self, done: usize) -> bool {
        if done >= self.cursor_done && done - self.cursor_done <= self.interval {
            return false;
        }
        let frame = self.frames.iter().rev().find(|(d, _)| *d <= done);
        let best = frame.map_or(0, |(d, _)| *d);
        if self.cursor_done <= done && self.cursor_done >= best {
            return false;
        }
        match frame {
            Some((_, f)) => self.cuts.thaw(f, &mut self.cursor),
            None => self.cursor = self.initial.clone(),
        }
        self.cursor_done = best;
        true
    }

    /// The stock with `done` moves cut and the next one cut over
    /// `fraction` of its way (0 to 1), and where the tool's controlled
    /// point is then (after the last move: where it ended).
    pub fn seek_partial(&mut self, done: usize, fraction: f64) -> (C::Stock, P3) {
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut stock = self.seek(done).clone();
        let total = self.moves();
        if done >= total {
            let tip = if total > 0 {
                self.cuts.tip(total - 1, 1.0)
            } else {
                [0.0; 3]
            };
            return (stock, tip);
        }
        if fraction > 0.0 {
            self.cuts.cut_part(&mut stock, done, fraction);
        }
        (stock, self.cuts.tip(done, fraction))
    }
}

// --- Milling: the height map. ---

/// A milling move of the program, with where it starts.
#[derive(Clone, Debug)]
struct Step {
    operation: usize,
    move_index: usize,
    cutter: usize,
    from: P3,
    m: Move,
}

/// A milling program's moves on the height map.
#[derive(Debug)]
pub struct MillCuts {
    steps: Vec<Step>,
    cutters: Vec<Cutter>,
    /// The bytes the keyframes' tiles take (each tile once).
    tile_bytes: Arc<AtomicUsize>,
}

impl Clone for MillCuts {
    fn clone(&self) -> Self {
        MillCuts {
            steps: self.steps.clone(),
            cutters: self.cutters.clone(),
            tile_bytes: Arc::default(),
        }
    }
}

/// The rows and columns of a keyframe's tile (simulation S4d). A band of
/// [`FRAME_ROWS`] rows is one thread's in the build, so each thread keeps
/// its own tiles.
pub const FRAME_ROWS: usize = 4;
pub const FRAME_COLS: usize = 256;

/// A keyframe: the heights in tiles, band by band, across each band; a
/// tile no move lowered since the keyframe before is that keyframe's
/// tile, shared, not copied (simulation S4d).
#[derive(Clone, Debug)]
pub struct MillFrame {
    tiles: Vec<Arc<Tile>>,
}

/// A tile's heights without loss, row by row: runs of equal values, or
/// the values when runs would take more.
#[derive(Debug)]
pub struct Tile {
    heights: TileHeights,
    bytes: usize,
    /// The count of the bytes all tiles take, which this one leaves when
    /// it goes.
    count: Arc<AtomicUsize>,
}

#[derive(Debug)]
enum TileHeights {
    Runs(Vec<(f64, u32)>),
    Values(Vec<f64>),
}

impl Drop for Tile {
    fn drop(&mut self) {
        self.count.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

impl Tile {
    /// A tile of `rows`, counted in `count`.
    fn of<'a>(rows: impl Iterator<Item = &'a [f64]> + Clone, count: &Arc<AtomicUsize>) -> Tile {
        let mut runs: Vec<(f64, u32)> = Vec::new();
        let mut nodes = 0;
        for row in rows.clone() {
            nodes += row.len();
            for &z in row {
                match runs.last_mut() {
                    Some((v, n)) if v.to_bits() == z.to_bits() => *n += 1,
                    _ => runs.push((z, 1)),
                }
            }
        }
        let run_bytes = runs.len() * std::mem::size_of::<(f64, u32)>();
        let value_bytes = nodes * std::mem::size_of::<f64>();
        let (heights, bytes) = if run_bytes < value_bytes {
            (TileHeights::Runs(runs), run_bytes)
        } else {
            (
                TileHeights::Values(rows.flatten().copied().collect()),
                value_bytes,
            )
        };
        let bytes = bytes + std::mem::size_of::<Tile>();
        count.fetch_add(bytes, Ordering::Relaxed);
        Tile {
            heights,
            bytes,
            count: count.clone(),
        }
    }

    /// Writes the tile into `rows` (as many as it has, each as wide).
    fn put<'a>(&self, rows: impl Iterator<Item = &'a mut [f64]>) {
        match &self.heights {
            TileHeights::Values(values) => {
                let mut k = 0;
                for row in rows {
                    let w = row.len();
                    row.copy_from_slice(&values[k..k + w]);
                    k += w;
                }
            }
            TileHeights::Runs(runs) => {
                let mut runs = runs.iter().copied();
                let mut current: Option<(f64, usize)> = None;
                for row in rows {
                    let mut c = 0;
                    while c < row.len() {
                        let (v, n) = match current.take() {
                            Some(r) => r,
                            None => match runs.next() {
                                Some((v, n)) => (v, n as usize),
                                None => return,
                            },
                        };
                        let take = n.min(row.len() - c);
                        row[c..c + take].fill(v);
                        c += take;
                        if take < n {
                            current = Some((v, n - take));
                        }
                    }
                }
            }
        }
    }
}

/// The tiles across a band, and the bands, of a grid.
fn frame_tiles(grid: &Grid) -> (usize, usize) {
    (grid.nx.div_ceil(FRAME_COLS), grid.ny.div_ceil(FRAME_ROWS))
}

/// The columns of the tile `c` across a band.
fn tile_cols(grid: &Grid, c: usize) -> Range<usize> {
    c * FRAME_COLS..((c + 1) * FRAME_COLS).min(grid.nx)
}

/// A build thread's bands of rows: the band `b` is the thread
/// `b % every`'s (simulation S4d). It cuts its rows of each move, notes
/// its tiles lowered, and keeps its tiles of each keyframe.
struct Bands {
    grid: Grid,
    bottom: f64,
    first: usize,
    every: usize,
    /// Its bands' heights, row by row.
    bands: Vec<Vec<f64>>,
    /// Its tiles lowered since its last keyframe, band by band.
    lowered: Vec<bool>,
    /// Its tiles of the last keyframe (weakly: a tile of a keyframe since
    /// dropped is copied again).
    last: Vec<Weak<Tile>>,
    /// The gouge check (simulation S5), when the build has one.
    check: Option<Arc<GougeCheck>>,
    /// How deep its nodes are known to lie below the part, band by band as
    /// `bands`: cut so on purpose; infinite once found gouged.
    known: Vec<Vec<f64>>,
}

impl NodeRows for Bands {
    fn owns(&self, j: usize) -> bool {
        (j / FRAME_ROWS) % self.every == self.first
    }

    fn row(&mut self, j: usize) -> &mut [f64] {
        let nx = self.grid.nx;
        let k = (j / FRAME_ROWS - self.first) / self.every;
        let r = j % FRAME_ROWS;
        &mut self.bands[k][r * nx..(r + 1) * nx]
    }
}

impl Bands {
    /// The map's bands shared out among `workers`.
    fn split(map: &HeightMap, workers: usize, check: Option<&Arc<GougeCheck>>) -> Vec<Bands> {
        let nx = map.grid.nx.max(1);
        let (across, _) = frame_tiles(&map.grid);
        let mut out: Vec<Bands> = (0..workers)
            .map(|first| Bands {
                grid: map.grid,
                bottom: map.bottom,
                first,
                every: workers,
                bands: Vec::new(),
                lowered: Vec::new(),
                last: Vec::new(),
                check: check.cloned(),
                known: Vec::new(),
            })
            .collect();
        for (b, band) in map.z.chunks(FRAME_ROWS * nx).enumerate() {
            let w = &mut out[b % workers];
            if let Some(check) = &w.check {
                // A node the start stock already has below the part (cut
                // by operations before the ones played) is no move's gouge.
                let first = b * FRAME_ROWS * nx;
                w.known.push(
                    band.iter()
                        .enumerate()
                        .map(|(e, z)| {
                            if check.heights[first + e] - z > check.tolerance {
                                f64::INFINITY
                            } else {
                                0.0
                            }
                        })
                        .collect(),
                );
            }
            w.bands.push(band.to_vec());
            w.lowered.extend(std::iter::repeat_n(true, across));
            w.last.extend(std::iter::repeat_n(Weak::new(), across));
        }
        out
    }

    /// Cuts its rows of the moves `range`: each move's removals there, and
    /// the deepest node it gouged first there (with the gouge check).
    fn cut(
        &mut self,
        cuts: &MillCuts,
        range: Range<usize>,
    ) -> (Vec<Vec<Removal>>, Vec<Option<Gouged>>) {
        let (grid, bottom) = (self.grid, self.bottom);
        let (across, _) = frame_tiles(&grid);
        let mut gouges = Vec::with_capacity(range.len());
        let found = range
            .map(|index| {
                let step = &cuts.steps[index];
                let removals = cut_move_rows(
                    PLAYER_SEARCH,
                    grid,
                    bottom,
                    self,
                    &cuts.cutters[step.cutter],
                    step.from,
                    &step.m,
                );
                for r in &removals {
                    if let Some([i0, i1, j0, j1]) = r.nodes {
                        for b in j0 / FRAME_ROWS..=j1 / FRAME_ROWS {
                            if b % self.every != self.first {
                                continue;
                            }
                            let k = (b - self.first) / self.every;
                            for c in i0 / FRAME_COLS..=i1 / FRAME_COLS {
                                self.lowered[k * across + c] = true;
                            }
                        }
                    }
                }
                gouges.push(self.gouged_by(&removals, step.operation));
                removals
            })
            .collect();
        (found, gouges)
    }

    /// The deepest of its nodes the move just cut (its `removals`) took
    /// below the part beyond the tolerance for the first time; each node
    /// is found once, at the first move that gouges it (none already below
    /// in the start stock). As deep as the `operation` is meant to cut into
    /// the part is no gouge, its own or of a move that passes there later.
    fn gouged_by(&mut self, removals: &[Removal], operation: usize) -> Option<Gouged> {
        let check = self.check.clone()?;
        let meant = check.meant.get(operation).map_or(&[][..], Vec::as_slice);
        let within = check.within.get(operation).and_then(Option::as_ref);
        let floor = check.floors.get(operation).and_then(Option::as_ref);
        let nx = self.grid.nx;
        let mut best: Option<Gouged> = None;
        for r in removals {
            let Some([i0, i1, j0, j1]) = r.nodes else {
                continue;
            };
            for j in j0..=j1.min(self.grid.ny.saturating_sub(1)) {
                if !self.owns(j) {
                    continue;
                }
                let k = (j / FRAME_ROWS - self.first) / self.every;
                let row = (j % FRAME_ROWS) * nx;
                for i in i0..=i1.min(nx.saturating_sub(1)) {
                    let z = self.bands[k][row + i];
                    let node = self.grid.index(i, j);
                    let part = check.heights[node];
                    let depth = part - z;
                    let known = &mut self.known[k][row + i];
                    if depth > check.tolerance && depth > *known {
                        let here = within.is_none_or(|nodes| nodes[node])
                            && floor.is_none_or(|low| z >= low[node] - check.tolerance);
                        if here && meant.iter().any(|m| m.covers(part, depth, check.tolerance)) {
                            *known = depth;
                            continue;
                        }
                        *known = f64::INFINITY;
                        let found = Gouged { depth, i, j, z };
                        if best.is_none_or(|b| found.deeper_than(&b)) {
                            best = Some(found);
                        }
                    }
                }
            }
        }
        best
    }

    /// Its tiles of a keyframe now, by their place in the frame.
    fn freeze(&mut self, count: &Arc<AtomicUsize>) -> Vec<(usize, Arc<Tile>)> {
        let nx = self.grid.nx;
        let (across, _) = frame_tiles(&self.grid);
        let mut out = Vec::with_capacity(self.lowered.len());
        for (k, band) in self.bands.iter().enumerate() {
            let b = self.first + k * self.every;
            for c in 0..across {
                let t = k * across + c;
                let kept = (!self.lowered[t]).then(|| self.last[t].upgrade()).flatten();
                let tile = kept.unwrap_or_else(|| {
                    let cols = tile_cols(&self.grid, c);
                    Arc::new(Tile::of(
                        band.chunks(nx).map(|row| &row[cols.clone()]),
                        count,
                    ))
                });
                self.last[t] = Arc::downgrade(&tile);
                self.lowered[t] = false;
                out.push((b * across + c, tile));
            }
        }
        out
    }
}

impl Cuts for MillCuts {
    type Stock = HeightMap;
    type Frame = MillFrame;

    fn moves(&self) -> usize {
        self.steps.len()
    }

    fn cut(&self, stock: &mut HeightMap, index: usize) {
        let step = &self.steps[index];
        stock.cut_move_by(
            PLAYER_SEARCH,
            &self.cutters[step.cutter],
            step.from,
            &step.m,
        );
    }

    fn cut_part(&self, stock: &mut HeightMap, index: usize, fraction: f64) {
        let step = &self.steps[index];
        if let Some(part) = partial_move(step.from, &step.m, fraction) {
            stock.cut_move_by(PLAYER_SEARCH, &self.cutters[step.cutter], step.from, &part);
        }
    }

    fn tip(&self, index: usize, fraction: f64) -> P3 {
        let step = &self.steps[index];
        partial_move(step.from, &step.m, fraction.clamp(0.0, 1.0)).map_or(step.from, |m| m.to())
    }

    fn freeze(&self, map: &HeightMap) -> MillFrame {
        // Every tile copied (the build's threads share what they can).
        let nx = map.grid.nx.max(1);
        let (across, _) = frame_tiles(&map.grid);
        let mut tiles = Vec::new();
        for band in map.z.chunks(FRAME_ROWS * nx) {
            for c in 0..across {
                let cols = tile_cols(&map.grid, c);
                tiles.push(Arc::new(Tile::of(
                    band.chunks(nx).map(|row| &row[cols.clone()]),
                    &self.tile_bytes,
                )));
            }
        }
        MillFrame { tiles }
    }

    fn thaw(&self, frame: &MillFrame, map: &mut HeightMap) {
        let nx = map.grid.nx.max(1);
        let grid = map.grid;
        let (across, _) = frame_tiles(&grid);
        for (b, band) in map.z.chunks_mut(FRAME_ROWS * nx).enumerate() {
            for c in 0..across {
                let Some(tile) = frame.tiles.get(b * across + c) else {
                    return;
                };
                let cols = tile_cols(&grid, c);
                tile.put(band.chunks_mut(nx).map(|row| &mut row[cols.clone()]));
            }
        }
    }

    fn frames_bytes(&self, _frames: &[(usize, MillFrame)]) -> usize {
        // The tiles still held are the kept keyframes' (nothing else holds
        // them).
        self.tile_bytes.load(Ordering::Relaxed)
    }
}

impl MillCuts {
    /// The program's moves, each from where the tool is: as
    /// `stock::simulate`, an operation starts above its first point at the
    /// safe height after a tool change, else where the last one ended.
    pub fn of(program: &Program) -> MillCuts {
        let mut steps = Vec::new();
        let mut cutters = Vec::new();
        let mut previous: Option<(u32, P3)> = None;
        for (oi, op) in program.operations.iter().enumerate() {
            let Some(first) = op.toolpath.moves.first() else {
                continue;
            };
            cutters.push(Cutter::of(&op.tool));
            let cutter = cutters.len() - 1;
            let first_to = first.to();
            // As `stock::simulate`: above the first point at the safe
            // height after a change, else where the last operation ended.
            let mut at = match previous {
                Some((tool, end)) if tool == op.tool.number => end,
                _ => [first_to[0], first_to[1], first_to[2].max(program.safe_z)],
            };
            for (mi, m) in op.toolpath.moves.iter().enumerate() {
                steps.push(Step {
                    operation: oi,
                    move_index: mi,
                    cutter,
                    from: at,
                    m: *m,
                });
                at = m.to();
            }
            previous = Some((op.tool.number, at));
        }
        MillCuts {
            steps,
            cutters,
            tile_bytes: Arc::default(),
        }
    }
}

/// The program cut out of `stock` to its end, without keyframes (the
/// stock some operations leave, Simulate's selection from `earlier`);
/// `progress(done, total)` after each stretch of moves says whether to go
/// on.
pub fn cut_program(
    program: &Program,
    stock: &mut HeightMap,
    progress: impl FnMut(usize, usize) -> bool,
) -> Result<(), Stopped> {
    // On threads, as the playback is built (simulation S4d).
    *stock = cut_on_threads(
        &MillCuts::of(program),
        stock,
        None,
        None,
        progress,
        |_, _, _| {},
    )?
    .0;
    Ok(())
}

/// Every move of `cuts` cut out of `stock`, in order.
pub fn cut_all<C: Cuts>(
    cuts: &C,
    stock: &mut C::Stock,
    mut progress: impl FnMut(usize, usize) -> bool,
) -> Result<(), Stopped> {
    let total = cuts.moves();
    for index in 0..total {
        cuts.cut(stock, index);
        if !progress(index + 1, total) {
            return Err(Stopped);
        }
    }
    Ok(())
}

/// Cuts `cuts` out of `stock` to its end on threads, the map's bands of
/// rows side by side, each thread its own from start to end without
/// waiting for the others (simulation S4d): each node is cut as one thread
/// cuts it, so the stock is the same whatever the threads; each move's
/// removals, the threads' added up in order (the volume to rounding), go
/// to `count_move(index, removals)`. With a `budget`, keyframes within it
/// (and how far apart); `progress(done, total)` after each stretch of
/// moves says whether to go on.
#[allow(clippy::type_complexity)]
fn cut_on_threads(
    cuts: &MillCuts,
    stock: &HeightMap,
    budget: Option<usize>,
    check: Option<&Arc<GougeCheck>>,
    mut progress: impl FnMut(usize, usize) -> bool,
    mut count_move: impl FnMut(usize, &[Removal], Option<Gouged>),
) -> Result<(HeightMap, Vec<(usize, MillFrame)>, usize), Stopped> {
    let total = cuts.moves();
    let workers = if stock.grid.nodes() < PARALLEL_NODES {
        1
    } else {
        workers()
    };
    let (across, down) = frame_tiles(&stock.grid);
    let mut frames: Vec<(usize, MillFrame)> = Vec::new();
    let mut interval = FIRST_INTERVAL;
    let shares = Bands::split(stock, workers, check);
    // The keyframes' spacing as the build last set it: a thread that
    // read it before it doubled keeps a few tiles too many, dropped.
    let spacing = AtomicUsize::new(if budget.is_some() {
        interval
    } else {
        usize::MAX
    });
    let (cuts_ref, spacing_ref) = (cuts, &spacing);
    let end = std::thread::scope(|scope| -> Result<HeightMap, Stopped> {
        let mut links = Vec::new();
        for mut share in shares {
            let (tx, rx) = mpsc::sync_channel::<Chunk>(CHUNKS_AHEAD);
            let thread = scope.spawn(move || {
                let mut index = 0;
                while index < total {
                    let done = (index + FIRST_INTERVAL).min(total);
                    let (found, gouges) = share.cut(cuts_ref, index..done);
                    let every = spacing_ref.load(Ordering::Relaxed);
                    let tiles = (done.is_multiple_of(every) && done < total)
                        .then(|| share.freeze(&cuts_ref.tile_bytes));
                    if tx
                        .send(Chunk {
                            found,
                            gouges,
                            tiles,
                        })
                        .is_err()
                    {
                        break;
                    }
                    index = done;
                }
                share
            });
            links.push((rx, thread));
        }
        let mut index = 0;
        while index < total {
            let done = (index + FIRST_INTERVAL).min(total);
            let chunks: Vec<Chunk> = links
                .iter()
                .map(|(rx, _)| rx.recv().expect("a cutting thread stopped"))
                .collect();
            for k in 0..done - index {
                let legs = chunks[0].found[k].len();
                let removals: Vec<Removal> = (0..legs)
                    .map(|leg| {
                        let mut sum = Removal::default();
                        for chunk in &chunks {
                            sum.add(chunk.found[k][leg], 0.0, 1.0);
                        }
                        sum
                    })
                    .collect();
                // Each node is one thread's: the deepest of the threads'.
                let gouged = chunks
                    .iter()
                    .filter_map(|c| c.gouges.get(k).copied().flatten())
                    .fold(None, |best: Option<Gouged>, g| match best {
                        Some(b) if !g.deeper_than(&b) => Some(b),
                        _ => Some(g),
                    });
                count_move(index + k, &removals, gouged);
            }
            if let Some(budget) = budget
                && done.is_multiple_of(interval)
                && done < total
                && chunks.iter().all(|c| c.tiles.is_some())
            {
                let mut tiles: Vec<Option<Arc<Tile>>> = vec![None; across * down];
                for chunk in chunks {
                    for (at, tile) in chunk.tiles.into_iter().flatten() {
                        tiles[at] = Some(tile);
                    }
                }
                let frame = MillFrame {
                    tiles: tiles.into_iter().flatten().collect(),
                };
                keep_frame(&mut frames, &mut interval, budget, done, frame, |_| {
                    cuts.tile_bytes.load(Ordering::Relaxed)
                });
                spacing.store(interval, Ordering::Relaxed);
            }
            if !progress(done, total) {
                return Err(Stopped);
            }
            index = done;
        }
        // The threads' bands back into one map.
        let mut end = stock.clone();
        let nx = end.grid.nx.max(1);
        let mut bands: Vec<Option<Vec<f64>>> = vec![None; down];
        for (rx, thread) in links {
            drop(rx);
            let share = thread
                .join()
                .unwrap_or_else(|e| std::panic::resume_unwind(e));
            for (k, band) in share.bands.into_iter().enumerate() {
                bands[share.first + k * share.every] = Some(band);
            }
        }
        for (out, band) in end.z.chunks_mut(FRAME_ROWS * nx).zip(bands) {
            if let Some(band) = band {
                out.copy_from_slice(&band);
            }
        }
        Ok(end)
    })?;
    Ok((end, frames, interval))
}

/// A build thread's cut of [`FIRST_INTERVAL`] moves on its bands: each
/// move's removals there, and its tiles when a keyframe falls after them.
struct Chunk {
    found: Vec<Vec<Removal>>,
    gouges: Vec<Option<Gouged>>,
    tiles: Option<Vec<(usize, Arc<Tile>)>>,
}

/// What the build checks the moves for beyond the rapids (simulation S5):
/// for each node, the height a cut below which by more than `tolerance`
/// gouges the part ([`crate::stock::gouge_heights`]).
#[derive(Clone, Debug)]
pub struct GougeCheck {
    pub heights: Vec<f64>,
    pub tolerance: f64,
    /// How each of the program's operations cuts into the part on purpose,
    /// as an engraving does and a break of an edge the model has sharp: one
    /// for each of its areas or lines, any one of which is enough for a
    /// node; not at all for those left out.
    pub meant: Vec<Vec<Meant>>,
    /// Where each of the program's operations is to cut so, by the grid's
    /// nodes: elsewhere nothing of it is meant. Everywhere for one with none
    /// and for those left out.
    pub within: Vec<Option<Arc<Vec<bool>>>>,
    /// How low each of the program's operations is to cut at the grid's
    /// nodes (work Z), where that is not as deep all over: a cut below it is
    /// not meant. None for one with one depth and for those left out.
    pub floors: Vec<Option<Arc<Vec<f64>>>>,
}

/// What an operation is to cut out of the part for an area or a line: down
/// to `depth` below its surface (mm), where that lies no higher than `top`.
/// The part higher up (a boss beside an engraving) is not its to cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meant {
    pub depth: f64,
    pub top: f64,
}

impl Meant {
    /// Whether a cut `depth` below the part, at `part` there, is meant.
    fn covers(&self, part: f64, depth: f64, tolerance: f64) -> bool {
        part <= self.top + tolerance && depth <= self.depth + tolerance
    }

    /// `all` without those that another one covers: a text's letters on one
    /// face are one, areas at two heights stay two.
    pub fn widest(mut all: Vec<Meant>) -> Vec<Meant> {
        all.sort_by(|a, b| b.top.total_cmp(&a.top).then(b.depth.total_cmp(&a.depth)));
        let mut deepest = 0.0;
        all.retain(|m| {
            let more = m.depth > deepest;
            if more {
                deepest = m.depth;
            }
            more
        });
        all
    }
}

/// A node a move gouged first: how deep below the part, its column and
/// row, its height after the move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gouged {
    depth: f64,
    i: usize,
    j: usize,
    z: f64,
}

impl Gouged {
    /// Deeper, or as deep and first by row then column: one order
    /// whatever the threads.
    fn deeper_than(&self, other: &Gouged) -> bool {
        self.depth > other.depth
            || (self.depth == other.depth && (self.j, self.i) < (other.j, other.i))
    }
}

/// A move that cuts into the part (simulation S5): the first move to take
/// a node below the part beyond the tolerance, with the deepest such node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GougeMove {
    pub operation: usize,
    pub move_index: usize,
    /// The move's index in the program.
    pub index: usize,
    /// How deep below the part (mm).
    pub depth: f64,
    /// The node, at the stock's height after the move (work coordinates).
    pub at: P3,
}

/// A move straight down at a feed into the stock as it was just before the
/// move (mitcad#8011).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlungeCut {
    pub operation: usize,
    pub move_index: usize,
    /// The most it lowers the stock (mm).
    pub depth: f64,
    /// Where the tip first cuts (work coordinates).
    pub at: P3,
}

/// How many chunks a build thread may cut ahead of the build.
const CHUNKS_AHEAD: usize = 256;

/// Adds what the move `index` took off (`removals`, one per line it is
/// written as) to `removed`, and a rapid's cut into the stock to
/// `rapid_cuts`.
fn count(
    cuts: &MillCuts,
    index: usize,
    removals: &[Removal],
    removed: &mut f64,
    rapid_cuts: &mut Vec<RapidCut>,
) {
    let step = &cuts.steps[index];
    let rapid = matches!(step.m, Move::Rapid { .. });
    let to = step.m.to();
    let legs = if rapid {
        rapid_legs(step.from, to)
    } else {
        vec![(step.from, to)]
    };
    for (leg, removal) in removals.iter().enumerate() {
        *removed += removal.volume;
        if rapid && removal.cut(RAPID_TOLERANCE) {
            let (a, b) = legs.get(leg).copied().unwrap_or((step.from, to));
            let s = removal.first.unwrap_or(0.0);
            rapid_cuts.push(RapidCut {
                message: String::new(),
                operation: step.operation,
                move_index: step.move_index,
                leg,
                depth: removal.depth,
                at: std::array::from_fn(|k| a[k] + (b[k] - a[k]) * s),
            });
        }
    }
}

/// A stretch of moves this long or longer is cut on the processor's cores.
const MOVES_ON_THREADS: usize = 8;

/// Bands of a map's rows, every so many of them one thread's.
struct EveryBand<'a> {
    nx: usize,
    first: usize,
    every: usize,
    bands: Vec<&'a mut [f64]>,
}

impl NodeRows for EveryBand<'_> {
    fn owns(&self, j: usize) -> bool {
        (j / FRAME_ROWS) % self.every == self.first
    }

    fn row(&mut self, j: usize) -> &mut [f64] {
        let r = j % FRAME_ROWS * self.nx;
        &mut self.bands[j / FRAME_ROWS / self.every][r..r + self.nx]
    }
}

impl MillCuts {
    /// Cuts the moves `moves` in order, marking the tiles they lower: bands
    /// of rows side by side on threads when they are many. The stock is the
    /// one [`Cuts::cut`] gives, to the bit, whatever the threads.
    fn cut_marking(&self, stock: &mut HeightMap, moves: Range<usize>, lowered: &mut Tiles) {
        let (grid, bottom) = (stock.grid, stock.bottom);
        let threads = if moves.len() < MOVES_ON_THREADS || grid.nodes() < PARALLEL_NODES {
            1
        } else {
            workers()
        };
        let cut = |rows: &mut EveryBand<'_>| {
            let mut marked = Tiles::none(&grid);
            for index in moves.clone() {
                let step = &self.steps[index];
                let cutter = &self.cutters[step.cutter];
                let removals = cut_move_rows(
                    PLAYER_SEARCH,
                    grid,
                    bottom,
                    rows,
                    cutter,
                    step.from,
                    &step.m,
                );
                for nodes in removals.iter().filter_map(|r| r.nodes) {
                    marked.mark_nodes(nodes);
                }
            }
            marked
        };
        let nx = grid.nx.max(1);
        let mut shares: Vec<EveryBand<'_>> = (0..threads)
            .map(|first| EveryBand {
                nx,
                first,
                every: threads,
                bands: Vec::new(),
            })
            .collect();
        for (b, band) in stock.z.chunks_mut(FRAME_ROWS * nx).enumerate() {
            shares[b % threads].bands.push(band);
        }
        let Some((mine, others)) = shares.split_first_mut() else {
            return;
        };
        let cut = &cut;
        std::thread::scope(|scope| {
            let hands: Vec<_> = others
                .iter_mut()
                .map(|rows| scope.spawn(|| cut(rows)))
                .collect();
            lowered.mark(&cut(mine));
            for hand in hands {
                lowered.mark(&hand.join().expect("a cutting thread"));
            }
        });
    }
}

/// The stock Simulate shows: the cursor's, with the move in flight cut to
/// its share.
#[derive(Clone, Debug)]
struct Shown {
    map: HeightMap,
    /// The tiles that move lowered.
    in_flight: Tiles,
}

/// A milling program's stock at any place.
#[derive(Clone, Debug)]
pub struct Playback {
    keys: Keyframes<MillCuts>,
    shown: Option<Shown>,
    /// The program's rapids into the stock and the volume it takes off.
    pub rapid_cuts: Vec<RapidCut>,
    pub removed: f64,
    /// The moves that cut into the part, in order (with a gouge check).
    pub gouges: Vec<GougeMove>,
    /// The plunges into the stock, in order.
    pub plunges: Vec<PlungeCut>,
    /// The stock at the end.
    pub end: HeightMap,
}

impl Playback {
    /// Cuts the program out of `stock` to its end, keeping keyframes
    /// within `budget` bytes, on threads ([`cut_on_threads`]);
    /// `progress(done, total)` after each stretch of moves says whether to
    /// go on (false: stopped, nothing kept).
    pub fn build(
        program: &Program,
        stock: HeightMap,
        budget: usize,
        progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Playback, Stopped> {
        Self::build_checked(program, stock, budget, None, progress)
    }

    /// [`Playback::build`], and with `check` the moves that cut into the
    /// part found as they are cut (simulation S5): the same nodes and
    /// depths as [`crate::stock::remaining`]'s gouges at the end, each at
    /// the first move that took it below.
    pub fn build_checked(
        program: &Program,
        stock: HeightMap,
        budget: usize,
        check: Option<GougeCheck>,
        progress: impl FnMut(usize, usize) -> bool,
    ) -> Result<Playback, Stopped> {
        let cuts = MillCuts::of(program);
        let check = check
            .filter(|c| c.heights.len() == stock.z.len())
            .map(Arc::new);
        let grid = stock.grid;
        let mut rapid_cuts = Vec::new();
        let mut gouges = Vec::new();
        let mut plunges = Vec::new();
        let mut removed = 0.0;
        let (end, frames, interval) = cut_on_threads(
            &cuts,
            &stock,
            Some(budget),
            check.as_ref(),
            progress,
            |index, removals, gouged| {
                count(&cuts, index, removals, &mut removed, &mut rapid_cuts);
                let step = &cuts.steps[index];
                if kind_of(Some(step.from), &step.m) == MoveKind::Plunge
                    && let Some(cut) = removals.iter().find(|r| r.cut(RAPID_TOLERANCE))
                {
                    let (from, to) = (step.from, step.m.to());
                    let s = cut.first.unwrap_or(0.0);
                    plunges.push(PlungeCut {
                        operation: step.operation,
                        move_index: step.move_index,
                        depth: cut.depth,
                        at: std::array::from_fn(|k| from[k] + (to[k] - from[k]) * s),
                    });
                }
                if let Some(g) = gouged {
                    gouges.push(GougeMove {
                        operation: step.operation,
                        move_index: step.move_index,
                        index,
                        depth: g.depth,
                        at: [grid.x(g.i), grid.y(g.j), g.z],
                    });
                }
            },
        )?;
        let keys = Keyframes::assembled(cuts, stock, frames, interval, budget, end.clone());
        Ok(Playback {
            keys,
            shown: None,
            rapid_cuts,
            removed,
            gouges,
            plunges,
            end,
        })
    }

    /// The moves of the program.
    pub fn moves(&self) -> usize {
        self.keys.moves()
    }

    /// The keyframes kept and how far apart (moves).
    pub fn keyframes(&self) -> (usize, usize) {
        self.keys.keyframes()
    }

    /// The bytes the keyframes take.
    pub fn keyframe_bytes(&self) -> usize {
        self.keys.keyframe_bytes()
    }

    pub fn initial(&self) -> &HeightMap {
        self.keys.initial()
    }

    /// The operation and move index of the move `index` of the program.
    pub fn place(&self, index: usize) -> Option<(usize, usize)> {
        self.keys
            .cuts
            .steps
            .get(index)
            .map(|s| (s.operation, s.move_index))
    }

    /// The index in the program of an operation's move.
    pub fn index_of(&self, operation: usize, move_index: usize) -> Option<usize> {
        self.keys
            .cuts
            .steps
            .iter()
            .position(|s| s.operation == operation && s.move_index == move_index)
    }

    /// Names the rapid cuts' operations (`names` by operation index).
    pub fn name_rapid_cuts(&mut self, names: &[String]) {
        for cut in &mut self.rapid_cuts {
            cut.message = rapid_cut_message(names.get(cut.operation).map_or("", String::as_str));
        }
    }

    /// The stock after `done` moves (all, when more).
    pub fn seek(&mut self, done: usize) -> &HeightMap {
        self.shown = None;
        self.keys.seek(done)
    }

    /// The stock with `done` moves cut and the next one cut over
    /// `fraction` of its way (0 to 1), and where the tool's tip is then.
    pub fn seek_partial(&mut self, done: usize, fraction: f64) -> (HeightMap, P3) {
        self.shown = None;
        self.keys.seek_partial(done, fraction)
    }

    /// [`Playback::seek_partial`] on one stock kept from place to place,
    /// changed where the moves in between touched it: that stock, and the
    /// tip; the tiles that may have changed since the last call are marked
    /// in `changed` (all of them at first).
    pub fn show(&mut self, done: usize, fraction: f64, changed: &mut Tiles) -> (&HeightMap, P3) {
        let total = self.moves();
        let done = done.min(total);
        let grid = self.keys.initial.grid;
        let shown = self.shown.get_or_insert_with(|| {
            changed.mark_all();
            Shown {
                map: self.keys.cursor.clone(),
                in_flight: Tiles::none(&grid),
            }
        });
        let mut touched = std::mem::replace(&mut shown.in_flight, Tiles::none(&grid));
        if self.keys.start_for(done) {
            touched.mark_all();
        }
        let from = self.keys.cursor_done;
        if from < done {
            self.keys
                .cuts
                .cut_marking(&mut self.keys.cursor, from..done, &mut touched);
            self.keys.cursor_done = done;
        }
        shown.map.take_tiles(&self.keys.cursor, &touched);
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let tip = if done < total {
            let step = &self.keys.cuts.steps[done];
            if let Some(part) = partial_move(step.from, &step.m, fraction) {
                let cutter = &self.keys.cuts.cutters[step.cutter];
                for removal in shown
                    .map
                    .cut_move_by(PLAYER_SEARCH, cutter, step.from, &part)
                {
                    if let Some(nodes) = removal.nodes {
                        shown.in_flight.mark_nodes(nodes);
                    }
                }
            }
            self.keys.cuts.tip(done, fraction)
        } else if total > 0 {
            self.keys.cuts.tip(total - 1, 1.0)
        } else {
            [0.0; 3]
        };
        touched.mark(&shown.in_flight);
        changed.mark(&touched);
        (&shown.map, tip)
    }

    /// Where the tip is `fraction` of the way through the move `index`.
    pub fn tip(&self, index: usize, fraction: f64) -> Option<P3> {
        (index < self.moves()).then(|| self.keys.cuts.tip(index, fraction))
    }
}

/// The first `fraction` of the move from `from` (none for nothing of
/// it): a line or an arc to the point that far along it, a rapid along
/// its legs as the posts write them.
pub fn partial_move(from: P3, m: &Move, fraction: f64) -> Option<Move> {
    if fraction <= 0.0 {
        return None;
    }
    if fraction >= 1.0 {
        return Some(*m);
    }
    let lerp = |a: P3, b: P3, s: f64| -> P3 { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * s) };
    Some(match *m {
        Move::Line { to, feed } => Move::Line {
            to: lerp(from, to, fraction),
            feed,
        },
        Move::Rapid { to } => {
            let legs = rapid_legs(from, to);
            let lengths: Vec<f64> = legs
                .iter()
                .map(|(a, b)| crate::toolpath::dist3(*a, *b))
                .collect();
            let total: f64 = lengths.iter().sum();
            if total <= 0.0 {
                return Some(*m);
            }
            let mut want = total * fraction;
            let mut point = to;
            for ((a, b), len) in legs.iter().zip(&lengths) {
                if want <= *len {
                    point = lerp(*a, *b, if *len > 0.0 { want / len } else { 1.0 });
                    break;
                }
                want -= len;
            }
            Move::Rapid { to: point }
        }
        Move::Arc {
            to,
            center,
            ccw,
            feed,
        } => {
            let sweep = arc_sweep([from[0], from[1]], [to[0], to[1]], center, ccw);
            let a0 = (from[1] - center[1]).atan2(from[0] - center[0]);
            let r = (from[0] - center[0]).hypot(from[1] - center[1]);
            let a = a0 + sweep * fraction;
            Move::Arc {
                to: [
                    center[0] + r * a.cos(),
                    center[1] + r * a.sin(),
                    from[2] + (to[2] - from[2]) * fraction,
                ],
                center,
                ccw,
                feed,
            }
        }
    })
}

#[cfg(test)]
#[path = "playback_tests.rs"]
mod tests;
