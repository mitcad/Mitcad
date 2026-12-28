// SPDX-License-Identifier: MIT
//! The flow stepped on the CPU's cores: each box's planes are shared out
//! over threads (`std::thread::scope`), and a cell only touches its own
//! places ([`crate::lattice`]), so the result does not depend on how many
//! there are. Eight cells of a row are collided at once (`crate::lanes`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::backend::{Backend, Macro, Sample, reflect};
use crate::collide::{collide, collide_pushed};
use crate::error::FlowError;
use crate::heat_cpu::{Pushing, Warmth};
use crate::lanes::{Base, Eight, LANES, Lanes};
use crate::lattice::{Places, Q, WEIGHTS, direction, opposite};
use crate::tank::{Bound, Coalesce, Entering, Explode, FLUID, GHOST, Level, SKIP, Tank, WALL};

/// A thread is worth its start from about this many cells.
const CELLS_PER_THREAD: usize = 16_384;

/// How long a box's step runs before a stop may leave it halfway
/// (mitcad#6426): a step this short ends first, so that the flow kept is
/// whole; only a box so large that one step takes longer is torn, and its
/// flow is then not kept ([`Backend::whole`]).
const TEAR_AFTER: Duration = Duration::from_secs(1);

/// A stop looked at within a step, from its `after` on.
#[derive(Clone, Copy)]
pub(crate) struct Tear<'a> {
    pub(crate) stop: &'a AtomicBool,
    pub(crate) began: Instant,
    pub(crate) after: Duration,
}

impl Tear<'_> {
    pub(crate) fn now(&self) -> bool {
        self.stop.load(Ordering::Relaxed) && self.began.elapsed() >= self.after
    }
}

/// A box's flow.
struct State {
    f: Vec<f32>,
    /// Whether it has taken an odd number of steps.
    odd: bool,
    /// What each wall cell's walls send back at the next step.
    back: Vec<[f32; Q]>,
    /// The sums of the mean.
    sums: Vec<Macro>,
    /// The first wall cell of each plane, and their number.
    planes: Vec<usize>,
}

/// The CPU backend.
pub struct Cpu<'t> {
    tank: &'t Tank,
    states: Vec<State>,
    /// What arrives from outside the outermost box.
    entering: Vec<Run>,
    averaged: usize,
    threads: usize,
    /// The heat the air carries (mitcad#6431).
    pub(crate) warmth: Option<Warmth<'t>>,
    /// Looked at before each box's step (mitcad#6426).
    stop: Option<&'t AtomicBool>,
    /// A step was left unfinished for it: the boxes are no longer at one
    /// time, and nothing more is stepped.
    stopped: bool,
    /// A box's step was itself left halfway (a step longer than
    /// `tear_after`): its flow is not whole.
    torn: bool,
    tear_after: Duration,
}

impl<'t> Cpu<'t> {
    /// The tank's first state, stepped by at most `threads` threads (0: the
    /// computer's cores).
    pub fn new(tank: &'t Tank, threads: usize) -> Self {
        match Self::new_until(tank, threads, None) {
            Ok(cpu) => cpu,
            Err(_) => unreachable!("only a stop flag ends it early"),
        }
    }

    /// [`Cpu::new`] that looks at `stop` while it fills the boxes, and
    /// then before each box's step (mitcad#6426): set, the filling ends with
    /// [`FlowError::Cancelled`], and so does [`Backend::run`] with the step
    /// it is in left unfinished. The flow then read is each box's after its
    /// last whole step, and the mean leaves that step out.
    pub fn new_until(
        tank: &'t Tank,
        threads: usize,
        stop: Option<&'t AtomicBool>,
    ) -> Result<Self, FlowError> {
        let threads = if threads > 0 {
            threads
        } else {
            std::thread::available_parallelism().map_or(1, usize::from)
        };
        let stopped = || stop.is_some_and(|flag| flag.load(Ordering::Relaxed));
        let states = tank
            .levels
            .iter()
            .enumerate()
            .map(|(index, level)| {
                let f = tank
                    .first_until(index, &stopped)
                    .ok_or(FlowError::Cancelled)?;
                let plane = level.places.cells[0] * level.places.cells[1];
                let planes = (0..=level.places.cells[2])
                    .map(|z| {
                        level
                            .walls
                            .partition_point(|w| (w.cell as usize) < z * plane)
                    })
                    .collect();
                let mut state = State {
                    f,
                    odd: false,
                    back: vec![[0.0; Q]; level.walls.len()],
                    sums: Vec::new(),
                    planes,
                };
                for k in 0..level.walls.len() {
                    state.meet(level, k);
                }
                Ok(state)
            })
            .collect::<Result<Vec<_>, FlowError>>()?;
        Ok(Self {
            tank,
            states,
            entering: runs(&tank.levels[0].places, &tank.bounds),
            averaged: 0,
            threads,
            warmth: None,
            stop,
            stopped: false,
            torn: false,
            tear_after: TEAR_AFTER,
        })
    }

    /// How long a box's step runs before a stop may leave it halfway (one
    /// second): shorter for the tests.
    pub fn set_tear_after(&mut self, after: Duration) {
        self.tear_after = after;
    }

    /// A box's populations.
    pub(crate) fn populations(&self, level: usize) -> &[f32] {
        &self.states[level].f
    }

    /// The steps in the mean.
    pub(crate) fn averaged(&self) -> usize {
        self.averaged
    }

    /// One step of box `index`, with the two steps of the box inside it;
    /// left where it is once the stop flag is set.
    fn advance(&mut self, index: usize, last: bool, average: bool, sample: &mut Sample) {
        if self.stopped || self.stop.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
            self.stopped = true;
            return;
        }
        let tank = self.tank;
        let level = &tank.levels[index];
        if index == 0 {
            enter(level, &self.entering, &mut self.states[0]);
            if let Some(warmth) = &mut self.warmth {
                warmth.edges();
            }
        }
        if let Some(inner) = tank.levels.get(index + 1) {
            let (outer_states, inner_states) = self.states.split_at_mut(index + 1);
            explode(
                level,
                &outer_states[index],
                inner,
                &mut inner_states[0],
                &inner.explode,
            );
            if let Some(warmth) = &mut self.warmth {
                warmth.explode(index, &inner.explode);
            }
            self.advance(index + 1, false, average, sample);
            self.advance(index + 1, last, average, sample);
            if self.stopped {
                return;
            }
            let (outer_states, inner_states) = self.states.split_at_mut(index + 1);
            coalesce(
                level,
                &mut outer_states[index],
                inner,
                &inner_states[0],
                &inner.coalesce,
            );
        }
        // A step that runs long stops inside too, plane by plane.
        let tear = self.stop.map(|stop| Tear {
            stop,
            began: Instant::now(),
            after: self.tear_after,
        });
        if let Some(warmth) = &mut self.warmth
            && !warmth.step(index, self.threads, last && average, tear)
        {
            self.stopped = true;
            self.torn = true;
            return;
        }
        let pushing = self.warmth.as_mut().map(|warmth| warmth.pushing(index));
        let Some(taken) = step(
            level,
            &mut self.states[index],
            self.threads,
            last,
            last && average,
            pushing,
            tear,
        ) else {
            self.stopped = true;
            self.torn = true;
            return;
        };
        for d in 0..3 {
            sample.force[d] += taken[d] * level.force_scale;
            sample.torque[d] += taken[d + 3] * level.force_scale * level.size
                / tank.levels[tank.levels.len() - 1].size;
        }
    }
}

impl Backend for Cpu<'_> {
    fn device(&self) -> String {
        "CPU".to_owned()
    }

    fn whole(&self) -> bool {
        !self.torn
    }

    fn run(
        &mut self,
        steps: usize,
        average: bool,
        samples: &mut Vec<Sample>,
    ) -> Result<(), FlowError> {
        if average {
            for (state, level) in self.states.iter_mut().zip(&self.tank.levels) {
                if state.sums.is_empty() {
                    state.sums = vec![[0.0; 4]; level.places.count()];
                }
            }
        }
        for _ in 0..steps {
            let mut sample = Sample::default();
            self.advance(0, true, average, &mut sample);
            if self.stopped {
                return Err(FlowError::Cancelled);
            }
            self.averaged += usize::from(average);
            samples.push(sample);
        }
        Ok(())
    }

    fn restart_mean(&mut self) -> Result<(), FlowError> {
        self.averaged = 0;
        for state in &mut self.states {
            state.sums.fill([0.0; 4]);
        }
        if let Some(warmth) = &mut self.warmth {
            warmth.restart_mean();
        }
        Ok(())
    }

    fn now(&mut self, level: usize) -> Result<Vec<Macro>, FlowError> {
        let state = &self.states[level];
        let level = &self.tank.levels[level];
        Ok(own_cells(level, |cell| {
            if level.kinds[cell] == SKIP {
                return [0.0; 4];
            }
            let f = state.leaving(level, cell);
            macros_of(&f)
        }))
    }

    fn mean(&mut self, level: usize) -> Result<Vec<Macro>, FlowError> {
        if self.averaged == 0 {
            return self.now(level);
        }
        let over = 1.0 / self.averaged as f32;
        let state = &self.states[level];
        Ok(own_cells(&self.tank.levels[level], |cell| {
            state.sums[cell].map(|v| v * over)
        }))
    }
}

/// A value of each of a box's own cells: its planes shared out over the
/// cores, so that the last results of a large box are read in a fraction of
/// a second (mitcad#6426: a solve stopped by the user ends with them).
pub(crate) fn own_cells(level: &Level, value: impl Fn(usize) -> Macro + Sync) -> Vec<Macro> {
    own_values(level, |here| value(level.place(here)))
}

/// What `value` gives for each of a box's own cells by its place among
/// them, X first, on the computer's cores (mitcad#6426: a solve that was
/// stopped reads its last flow in time).
pub(crate) fn own_values<T: Copy + Default + Send>(
    level: &Level,
    value: impl Fn([usize; 3]) -> T + Sync,
) -> Vec<T> {
    let own = level.places.cells.map(|c| c - 2 * level.margin);
    let plane = own[0] * own[1];
    let mut out = vec![T::default(); plane * own[2]];
    let fill = |z0: usize, part: &mut [T]| {
        for (k, values) in part.chunks_mut(plane.max(1)).enumerate() {
            let z = z0 + k;
            for y in 0..own[1] {
                for x in 0..own[0] {
                    values[x + own[0] * y] = value([x, y, z]);
                }
            }
        }
    };
    let threads = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(out.len() / CELLS_PER_THREAD)
        .min(own[2])
        .max(1);
    if threads == 1 {
        fill(0, &mut out);
        return out;
    }
    let per = own[2].div_ceil(threads);
    std::thread::scope(|scope| {
        for (t, part) in out.chunks_mut(per * plane).enumerate() {
            let fill = &fill;
            scope.spawn(move || fill(t * per, part));
        }
    });
    out
}

/// The density less 1 and the velocity of a cell's populations.
pub(crate) fn macros_of(f: &[f32; Q]) -> Macro {
    let drho: f32 = f.iter().sum();
    let mut j = [0.0f32; 3];
    for (i, value) in f.iter().enumerate() {
        let c = direction(i);
        for d in 0..3 {
            j[d] += c[d] as f32 * value;
        }
    }
    let over = 1.0 / (1.0 + drho);
    [drho, j[0] * over, j[1] * over, j[2] * over]
}

impl State {
    /// What left a cell at its last step.
    fn leaving(&self, level: &Level, cell: usize) -> [f32; Q] {
        std::array::from_fn(|i| self.f[level.places.leaving(self.odd, cell, i)])
    }

    /// What wall cell `k`'s walls send back of what left it, as if it had
    /// not collided (the first state and the ghost cells).
    fn meet(&mut self, level: &Level, k: usize) {
        let wall = &level.walls[k];
        let f = self.leaving(level, wall.cell as usize);
        self.back[k] = reflect(wall, &f, &f);
    }
}

/// Populations that arrive from outside along one direction at cells that
/// follow each other along X, put in their places at once: an open side has
/// up to nine for each of its cells, more work one by one than the cells'
/// own step where the box is a cell thick (mitcad#7178).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Run {
    /// The first cell, and the place outside its population comes from.
    cell: usize,
    outside: usize,
    along: usize,
    /// How many cells.
    len: usize,
    /// The first cell's; the same value for all, or the cells after it.
    from: Entering,
}

/// The runs of what arrives from outside (`bounds` in the order of their
/// cells). Each population is read inside the box and put outside it, so
/// their order does not matter.
fn runs(places: &Places, bounds: &[Bound]) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    // Each direction's last run.
    let mut last = [usize::MAX; Q];
    for bound in bounds {
        let (cell, along) = (bound.cell as usize, bound.along as usize);
        if let Some(run) = runs.get_mut(last[along]) {
            let same = match (run.from, bound.from) {
                (Entering::Far(a), Entering::Far(b)) => a.to_bits() == b.to_bits(),
                (Entering::Copy(a), Entering::Copy(b)) => a as usize + run.len == b as usize,
                _ => false,
            };
            if same && run.cell + run.len == cell {
                run.len += 1;
                continue;
            }
        }
        last[along] = runs.len();
        runs.push(Run {
            cell,
            outside: places.neighbour(cell, opposite(along)),
            along,
            len: 1,
            from: bound.from,
        });
    }
    runs
}

/// Puts what arrives from outside the outermost box in its places.
fn enter(level: &Level, runs: &[Run], state: &mut State) {
    let sound = (1.0f32 / 3.0).sqrt();
    let leaves = level.places.leaves(state.odd);
    let place = |cell: usize, i: usize| leaves[i].wrapping_add(cell);
    let f = state.f.as_mut_slice();
    for run in runs {
        let (cell, i) = (run.cell, run.along);
        let to = place(run.outside, i);
        let value = match run.from {
            Entering::Far(value) => {
                f[to..to + run.len].fill(value);
                continue;
            }
            Entering::Outlet(upstream) => {
                let here = f[place(cell, i)];
                let up = f[place(upstream as usize, i)];
                sound * up + (1.0 - sound) * here
            }
            Entering::Pressure => {
                let left: [f32; Q] = std::array::from_fn(|k| f[place(cell, k)]);
                let [_, u, v, w] = macros_of(&left);
                held(i, [u, v, w]) - left[opposite(i)]
            }
            Entering::Copy(from) => {
                let from = place(from as usize, i);
                f.copy_within(from..from + run.len, to);
                continue;
            }
        };
        f[to] = value;
    }
}

/// Twice the even part of the equilibrium of density 1, less the weights.
fn held(i: usize, [u, v, w]: [f32; 3]) -> f32 {
    let c = direction(i).map(|c| c as f32);
    let cu = c[0] * u + c[1] * v + c[2] * w;
    2.0 * WEIGHTS[i] * (4.5 * cu * cu - 1.5 * (u * u + v * v + w * w))
}

/// Hands what left the outer cells to the inner box's ghost cells.
fn explode(outer: &Level, from: &State, inner: &Level, to: &mut State, ghosts: &[Explode]) {
    let [nx, ny, _] = outer.places.cells;
    let leaves = outer.places.leaves(from.odd);
    let ghost_leaves = inner.places.leaves(to.odd);
    // What left the outer cell, and a quarter of its slope along each axis:
    // read once for the ghost cells in it that follow each other.
    let mut read = None;
    let mut middle = [0.0f32; Q];
    let mut slopes = [[0.0f32; Q]; 3];
    for entry in ghosts {
        let of = (entry.outer, entry.lower, entry.upper);
        if read != Some(of) {
            read = Some(of);
            let place = entry.outer as usize;
            for i in 0..Q {
                middle[i] = from.f[leaves[i].wrapping_add(place)];
            }
            for (d, step) in [1, nx, nx * ny].into_iter().enumerate() {
                let lower = entry.lower >> d & 1 == 1;
                let upper = entry.upper >> d & 1 == 1;
                let sides = u8::from(lower) + u8::from(upper);
                if sides == 0 {
                    slopes[d] = [0.0; Q];
                    continue;
                }
                let share = 0.25 / f32::from(sides);
                let a = if lower { place - step } else { place };
                let b = if upper { place + step } else { place };
                for i in 0..Q {
                    let fb = from.f[leaves[i].wrapping_add(b)];
                    let fa = from.f[leaves[i].wrapping_add(a)];
                    slopes[d][i] = share * (fb - fa);
                }
            }
        }
        // Up or down each slope, by the half the ghost cell lies in.
        let sign = |d: u8| {
            if entry.half >> d & 1 == 1 {
                1.0f32
            } else {
                -1.0
            }
        };
        let (x, y, z) = (sign(0), sign(1), sign(2));
        let ghost = entry.ghost as usize;
        for i in 0..Q {
            let slope = x * slopes[0][i] + y * slopes[1][i] + z * slopes[2][i];
            to.f[ghost_leaves[i].wrapping_add(ghost)] = middle[i] + slope;
        }
        if let Some(k) = inner.kinds[ghost].checked_sub(WALL) {
            to.meet(inner, k as usize);
        }
    }
}

/// Hands what left the inner box to the outer cells beside it.
fn coalesce(outer: &Level, to: &mut State, inner: &Level, from: &State, cells: &[Coalesce]) {
    let [nx, ny, _] = inner.places.cells;
    let up = nx * ny;
    let eight = [0, up, 1, 1 + up, nx, nx + up, nx + 1, nx + 1 + up];
    let ghost_leaves = inner.places.leaves(from.odd);
    let leaves = outer.places.leaves(to.odd);
    for entry in cells {
        let cell = entry.outer as usize;
        for i in 0..Q {
            if entry.mask >> i & 1 == 0 {
                continue;
            }
            let lowest = ghost_leaves[i].wrapping_add(entry.ghosts as usize);
            let mut sum = 0.0f32;
            for s in &eight {
                sum += from.f[lowest.wrapping_add(*s)];
            }
            let under = outer.places.neighbour(cell, opposite(i));
            to.f[leaves[i].wrapping_add(under)] = 0.125 * sum;
        }
    }
}

/// A thread's part of a box: its planes of each array, the walls' and the
/// mean's.
struct Part<'a> {
    planes: std::ops::Range<usize>,
    /// By arriving direction.
    f: Vec<&'a mut [f32]>,
    back: &'a mut [[f32; Q]],
    first_wall: usize,
    sums: &'a mut [Macro],
    taken: &'a mut [[f64; 6]],
    /// The velocities the heat is carried by; none without heat.
    air: &'a mut [Macro],
}

/// The threads worth starting for `cells` in `planes`, of `threads`.
pub(crate) fn threads_for(threads: usize, cells: usize, planes: usize) -> usize {
    threads.min(cells / CELLS_PER_THREAD).clamp(1, planes)
}

/// One step of a box. Returns the force and torque on the bodies when
/// `record`ed, adds the flow to the mean's sums with `average`; none when
/// `tear` stopped it halfway (the box is then not at one time). With heat the
/// air is pushed, and its velocities are kept.
fn step(
    level: &Level,
    state: &mut State,
    threads: usize,
    record: bool,
    average: bool,
    pushing: Option<(Pushing<'_>, &mut [Macro])>,
    tear: Option<Tear<'_>>,
) -> Option<[f64; 6]> {
    let (pushing, air) = pushing.unzip();
    let pushing = pushing.as_ref();
    let places = &level.places;
    let [nx, ny, nz] = places.cells;
    let plane = nx * ny;
    let count = places.count();
    let work = nz - 2;
    let threads = threads_for(threads, count, work);
    // Each thread's planes.
    let cuts: Vec<usize> = (0..=threads).map(|t| 1 + work * t / threads).collect();
    let mut taken = vec![[0.0f64; 6]; work];
    {
        // The arrays by arriving direction, each cut at the threads' planes
        // moved down by one for the directions that come from below.
        let mut by_array: Vec<Option<&mut [f32]>> = state.f.chunks_mut(count).map(Some).collect();
        let mut views: Vec<Vec<&mut [f32]>> = (0..threads).map(|_| Vec::with_capacity(Q)).collect();
        for i in 0..Q {
            let (array, _) = places.arriving(state.odd, i);
            let below = usize::from(i / 9 == 2);
            let Some(mut rest) = by_array[array].take() else {
                continue;
            };
            rest = &mut rest[(cuts[0] - below) * plane..];
            for (t, view) in views.iter_mut().enumerate() {
                let (mine, others) = rest.split_at_mut((cuts[t + 1] - cuts[t]) * plane);
                view.push(mine);
                rest = others;
            }
        }
        let mut back = &mut state.back[state.planes[1]..];
        let mut sums: &mut [Macro] = if average {
            &mut state.sums[plane..]
        } else {
            &mut []
        };
        let warm = air.is_some();
        let mut air: &mut [Macro] = air.map_or(&mut [], |air| &mut air[plane..]);
        let mut taken = taken.as_mut_slice();
        let mut parts = Vec::with_capacity(threads);
        for (t, f) in views.into_iter().enumerate() {
            let planes = cuts[t]..cuts[t + 1];
            let walls = state.planes[planes.end] - state.planes[planes.start];
            let (mine, rest) = std::mem::take(&mut back).split_at_mut(walls);
            back = rest;
            let cells = if average { planes.len() * plane } else { 0 };
            let (my_sums, rest) = std::mem::take(&mut sums).split_at_mut(cells);
            sums = rest;
            let cells = if warm { planes.len() * plane } else { 0 };
            let (my_air, rest) = std::mem::take(&mut air).split_at_mut(cells);
            air = rest;
            let (my_taken, rest) = std::mem::take(&mut taken).split_at_mut(planes.len());
            taken = rest;
            parts.push(Part {
                first_wall: state.planes[planes.start],
                planes,
                f,
                back: mine,
                sums: my_sums,
                taken: my_taken,
                air: my_air,
            });
        }
        let last = parts.pop();
        let whole = std::thread::scope(|scope| {
            let others: Vec<_> = parts
                .into_iter()
                .map(|part| scope.spawn(move || step_part(level, part, record, pushing, tear)))
                .collect();
            let mut whole = last.is_none_or(|part| step_part(level, part, record, pushing, tear));
            for other in others {
                whole &= other
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
            }
            whole
        });
        if !whole {
            return None;
        }
    }
    state.odd = !state.odd;
    // Plane after plane, so that the sum does not depend on the threads.
    let mut total = [0.0; 6];
    for part in &taken {
        for (sum, value) in total.iter_mut().zip(part) {
            *sum += value;
        }
    }
    Some(total)
}

/// Eight cells' places of an array.
#[inline(always)]
pub(crate) fn eight(values: &[f32]) -> &[f32; LANES] {
    values.try_into().expect("eight places")
}

/// Eight cells' places of an array, to store in.
#[inline(always)]
pub(crate) fn eight_mut(values: &mut [f32]) -> &mut [f32; LANES] {
    values.try_into().expect("eight places")
}

/// Steps a thread's planes in the widest registers the processor has; false
/// when `tear` stopped it before the last.
fn step_part(
    level: &Level,
    part: Part<'_>,
    record: bool,
    pushing: Option<&Pushing<'_>>,
    tear: Option<Tear<'_>>,
) -> bool {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx") {
        // SAFETY: the processor has AVX.
        return unsafe { step_wide(level, part, record, pushing, tear) };
    }
    step_planes::<Base>(level, part, record, pushing, tear)
}

/// [`step_planes`] compiled for AVX.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx")]
fn step_wide(
    level: &Level,
    part: Part<'_>,
    record: bool,
    pushing: Option<&Pushing<'_>>,
    tear: Option<Tear<'_>>,
) -> bool {
    step_planes::<crate::lanes::Wide>(level, part, record, pushing, tear)
}

/// Steps a thread's planes; false when `tear` stopped it before the last.
#[inline(always)]
fn step_planes<V: Eight>(
    level: &Level,
    mut part: Part<'_>,
    record: bool,
    pushing: Option<&Pushing<'_>>,
    tear: Option<Tear<'_>>,
) -> bool {
    let [nx, ny, _] = level.places.cells;
    let plane = nx * ny;
    // The place of what arrives along `i` in this part's planes, from the
    // cell's: the arrays of the directions that come from below begin a
    // plane lower, so only the steps along X and Y are left.
    let shift: [isize; Q] = std::array::from_fn(|i| {
        if i > 13 {
            let c = direction(i);
            -(c[0] as isize + nx as isize * c[1] as isize)
        } else {
            0
        }
    });
    let averaging = !part.sums.is_empty();
    for (k, z) in part.planes.clone().enumerate() {
        if tear.is_some_and(|tear| tear.now()) {
            return false;
        }
        for y in 1..ny - 1 {
            let mut x = 1;
            while x < nx - 1 {
                let len = LANES.min(nx - 1 - x);
                let cell = x + nx * (y + ny * z);
                let kinds = &level.kinds[cell..cell + len];
                let local = x + nx * y + k * plane;
                x += len;
                let all = |what: u32| kinds.iter().all(|kind| *kind == what);
                if all(SKIP) {
                    continue;
                }
                if len == LANES && all(FLUID) {
                    let mut m = [Lanes::<V>::zero(); Q];
                    for i in 0..Q {
                        let from = local.wrapping_add_signed(shift[i]);
                        m[i] = Lanes::load(eight(&part.f[i][from..from + LANES]));
                    }
                    let (drho, u) = match pushing {
                        None => collide(&mut m, &level.rates),
                        Some(pushing) => {
                            let air = &mut part.air[local..local + LANES];
                            let push = pushing.of::<V>(cell, air);
                            let (drho, u) = collide_pushed(&mut m, &level.rates, &push);
                            let along = [u[0].values(), u[1].values(), u[2].values()];
                            for (lane, air) in air.iter_mut().enumerate() {
                                for d in 0..3 {
                                    air[d] = along[d][lane];
                                }
                            }
                            (drho, u)
                        }
                    };
                    for i in 0..Q {
                        let j = opposite(i);
                        let to = local.wrapping_add_signed(shift[j]);
                        m[i].store(eight_mut(&mut part.f[j][to..to + LANES]));
                    }
                    if averaging {
                        let flow = [drho.values(), u[0].values(), u[1].values(), u[2].values()];
                        for (lane, sum) in part.sums[local..local + LANES].iter_mut().enumerate() {
                            for d in 0..4 {
                                sum[d] += flow[d][lane];
                            }
                        }
                    }
                    continue;
                }
                // What lies in the cells' places.
                let mut held = [[0.0f32; LANES]; Q];
                for i in 0..Q {
                    let from = local.wrapping_add_signed(shift[i]);
                    let places = &part.f[i][from..from + len];
                    if len == LANES {
                        held[i] = *eight(places);
                    } else {
                        held[i][..len].copy_from_slice(places);
                    }
                }
                // Ghost cells pass it on as it is.
                if len == LANES && all(GHOST) {
                    for i in 0..Q {
                        let j = opposite(i);
                        let to = local.wrapping_add_signed(shift[j]);
                        *eight_mut(&mut part.f[j][to..to + LANES]) = held[i];
                    }
                    continue;
                }
                // What the walls send back in place of what arrives, and
                // nothing in the cells that are not stepped.
                let mut before = held;
                for (lane, kind) in kinds.iter().enumerate() {
                    if *kind == SKIP {
                        for i in 0..Q {
                            before[i][lane] = 0.0;
                        }
                    } else if *kind >= WALL {
                        let k = (*kind - WALL) as usize;
                        let wall = &level.walls[k];
                        let back = &part.back[k - part.first_wall];
                        for (i, q) in wall.q.iter().enumerate() {
                            if *q >= 0.0 {
                                before[opposite(i)][lane] = back[opposite(i)];
                            }
                        }
                    }
                }
                let mut m = [Lanes::<V>::zero(); Q];
                for i in 0..Q {
                    m[i] = Lanes::load(&before[i]);
                }
                let (drho, u) = match pushing {
                    None => collide(&mut m, &level.rates),
                    Some(pushing) => {
                        let push = pushing.of::<V>(cell, &part.air[local..local + len]);
                        collide_pushed(&mut m, &level.rates, &push)
                    }
                };
                let mut after = [[0.0f32; LANES]; Q];
                for i in 0..Q {
                    m[i].store(&mut after[i]);
                }
                // A ghost cell passes on what arrived, and the places of a
                // cell that is not stepped keep what lies in them.
                let is_ghost = |kind: u32| {
                    kind == GHOST || (kind >= WALL && level.walls[(kind - WALL) as usize].ghost)
                };
                for (lane, kind) in kinds.iter().enumerate() {
                    if *kind == SKIP {
                        for i in 0..Q {
                            after[i][lane] = held[opposite(i)][lane];
                        }
                    } else if is_ghost(*kind) {
                        for i in 0..Q {
                            after[i][lane] = before[i][lane];
                        }
                    }
                }
                for i in 0..Q {
                    let j = opposite(i);
                    let to = local.wrapping_add_signed(shift[j]);
                    let places = &mut part.f[j][to..to + len];
                    if len == LANES {
                        *eight_mut(places) = after[i];
                    } else {
                        places.copy_from_slice(&after[i][..len]);
                    }
                }
                let flow = [drho.values(), u[0].values(), u[1].values(), u[2].values()];
                for (lane, kind) in kinds.iter().enumerate() {
                    let ghost = is_ghost(*kind);
                    if pushing.is_some() && *kind != SKIP && !ghost {
                        let air = &mut part.air[local + lane];
                        for d in 0..3 {
                            air[d] = flow[d + 1][lane];
                        }
                    }
                    if averaging && *kind != SKIP && !ghost {
                        let sum = &mut part.sums[local + lane];
                        for d in 0..4 {
                            sum[d] += flow[d][lane];
                        }
                    }
                    let Some(index) = kind.checked_sub(WALL).map(|k| k as usize) else {
                        continue;
                    };
                    let wall = &level.walls[index];
                    let old: [f32; Q] = std::array::from_fn(|i| before[i][lane]);
                    let new: [f32; Q] = std::array::from_fn(|i| after[i][lane]);
                    let back = reflect(wall, &old, &new);
                    part.back[index - part.first_wall] = back;
                    if record && !ghost && wall.body != 0 {
                        let at = level.places.coords(cell + lane);
                        let middle = [0, 1, 2].map(|d| at[d] as f64 - level.centre[d]);
                        add_force(&mut part.taken[k], wall.body, &wall.q, &new, &back, middle);
                    }
                }
            }
        }
    }
    true
}

/// Adds what a wall cell gives the bodies: along each cut link the momentum
/// of what leaves and of what comes back (Mei, Yu, Shyy and Luo, Phys. Rev.
/// E 65 (2002) 041203, as the 2015 paper measures its sphere's drag).
fn add_force(
    taken: &mut [f64; 6],
    body: u32,
    q: &[f32; Q],
    leaving: &[f32; Q],
    back: &[f32; Q],
    middle: [f64; 3],
) {
    for i in 0..Q {
        if body >> i & 1 == 0 {
            continue;
        }
        let c = direction(i).map(f64::from);
        let amount = f64::from(leaving[i]) + f64::from(back[opposite(i)]);
        let force = c.map(|c| c * amount);
        let at = [0, 1, 2].map(|d| middle[d] + f64::from(q[i]) * c[d]);
        for d in 0..3 {
            let (e, g) = ((d + 1) % 3, (d + 2) % 3);
            taken[d] += force[d];
            taken[d + 3] += at[e] * force[g] - at[g] * force[e];
        }
    }
}
