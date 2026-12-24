// SPDX-License-Identifier: MIT
//! The flow stepped on the CPU's cores: each box's planes are shared out
//! over threads (`std::thread::scope`), and a cell only touches its own
//! places ([`crate::lattice`]), so the result does not depend on how many
//! there are.

use crate::backend::{Backend, Macro, Sample, reflect};
use crate::collide::collide;
use crate::error::FlowError;
use crate::lanes::{LANES, Lanes};
use crate::lattice::{Q, WEIGHTS, direction, opposite};
use crate::tank::{Bound, Coalesce, Entering, Explode, FLUID, GHOST, Level, SKIP, Tank, WALL};

/// A thread is worth its start from about this many cells.
const CELLS_PER_THREAD: usize = 16_384;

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
    averaged: usize,
    threads: usize,
}

impl<'t> Cpu<'t> {
    /// The tank's first state, stepped by at most `threads` threads (0: the
    /// computer's cores).
    pub fn new(tank: &'t Tank, threads: usize) -> Self {
        let threads = if threads > 0 {
            threads
        } else {
            std::thread::available_parallelism().map_or(1, usize::from)
        };
        let states = tank
            .levels
            .iter()
            .enumerate()
            .map(|(index, level)| {
                let plane = level.places.cells[0] * level.places.cells[1];
                let planes = (0..=level.places.cells[2])
                    .map(|z| {
                        level
                            .walls
                            .partition_point(|w| (w.cell as usize) < z * plane)
                    })
                    .collect();
                let mut state = State {
                    f: tank.first(index),
                    odd: false,
                    back: vec![[0.0; Q]; level.walls.len()],
                    sums: Vec::new(),
                    planes,
                };
                for k in 0..level.walls.len() {
                    state.meet(level, k);
                }
                state
            })
            .collect();
        Self {
            tank,
            states,
            averaged: 0,
            threads,
        }
    }

    /// One step of box `index`, with the two steps of the box inside it.
    fn advance(&mut self, index: usize, last: bool, average: bool, sample: &mut Sample) {
        let tank = self.tank;
        let level = &tank.levels[index];
        if index == 0 {
            enter(level, &tank.bounds, &mut self.states[0]);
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
            self.advance(index + 1, false, average, sample);
            self.advance(index + 1, last, average, sample);
            let (outer_states, inner_states) = self.states.split_at_mut(index + 1);
            coalesce(
                level,
                &mut outer_states[index],
                inner,
                &inner_states[0],
                &inner.coalesce,
            );
        }
        let taken = step(
            level,
            &mut self.states[index],
            self.threads,
            last,
            last && average,
        );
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

/// A value of each of a box's own cells.
pub(crate) fn own_cells(level: &Level, value: impl Fn(usize) -> Macro) -> Vec<Macro> {
    let own = level.places.cells.map(|c| c - 2 * level.margin);
    let mut out = Vec::with_capacity(own[0] * own[1] * own[2]);
    for z in 0..own[2] {
        for y in 0..own[1] {
            for x in 0..own[0] {
                out.push(value(level.place([x, y, z])));
            }
        }
    }
    out
}

/// The density less 1 and the velocity of a cell's populations.
fn macros_of(f: &[f32; Q]) -> Macro {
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

/// Puts what arrives from outside the outermost box in its places.
fn enter(level: &Level, bounds: &[Bound], state: &mut State) {
    let places = &level.places;
    let sound = (1.0f32 / 3.0).sqrt();
    for bound in bounds {
        let (cell, i) = (bound.cell as usize, bound.along as usize);
        let value = match bound.from {
            Entering::Far(value) => value,
            Entering::Outlet(upstream) => {
                let here = state.f[places.leaving(state.odd, cell, i)];
                let up = state.f[places.leaving(state.odd, upstream as usize, i)];
                sound * up + (1.0 - sound) * here
            }
            Entering::Pressure => {
                let f = state.leaving(level, cell);
                let [_, u, v, w] = macros_of(&f);
                held(i, [u, v, w]) - f[opposite(i)]
            }
            Entering::Copy(from) => state.f[places.leaving(state.odd, from as usize, i)],
        };
        let outside = places.neighbour(cell, opposite(i));
        state.f[places.leaving(state.odd, outside, i)] = value;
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
    for entry in ghosts {
        let place = entry.outer as usize;
        let mut slope = [0.0f32; Q];
        for (d, step) in [
            1,
            outer.places.cells[0],
            outer.places.cells[0] * outer.places.cells[1],
        ]
        .into_iter()
        .enumerate()
        {
            let lower = entry.lower >> d & 1 == 1;
            let upper = entry.upper >> d & 1 == 1;
            let sides = u8::from(lower) + u8::from(upper);
            if sides == 0 {
                continue;
            }
            let sign = if entry.half >> d & 1 == 1 {
                0.25
            } else {
                -0.25
            };
            let share = sign / f32::from(sides);
            let a = if lower { place - step } else { place };
            let b = if upper { place + step } else { place };
            for (i, s) in slope.iter_mut().enumerate() {
                let fb = from.f[outer.places.leaving(from.odd, b, i)];
                let fa = from.f[outer.places.leaving(from.odd, a, i)];
                *s += share * (fb - fa);
            }
        }
        let ghost = entry.ghost as usize;
        for (i, s) in slope.iter().enumerate() {
            let value = from.f[outer.places.leaving(from.odd, place, i)] + s;
            to.f[inner.places.leaving(to.odd, ghost, i)] = value;
        }
        if let Some(k) = inner.kinds[ghost].checked_sub(WALL) {
            to.meet(inner, k as usize);
        }
    }
}

/// Hands what left the inner box to the outer cells beside it.
fn coalesce(outer: &Level, to: &mut State, inner: &Level, from: &State, cells: &[Coalesce]) {
    let [nx, ny, _] = inner.places.cells;
    let eight = [0, 1, nx, nx + 1].map(|s| [s, s + nx * ny]);
    for entry in cells {
        let cell = entry.outer as usize;
        for i in 0..Q {
            if entry.mask >> i & 1 == 0 {
                continue;
            }
            let sum: f32 = eight
                .iter()
                .flatten()
                .map(|s| from.f[inner.places.leaving(from.odd, entry.ghosts as usize + s, i)])
                .sum();
            let under = outer.places.neighbour(cell, opposite(i));
            to.f[outer.places.leaving(to.odd, under, i)] = 0.125 * sum;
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
}

/// One step of a box. Returns the force and torque on the bodies when
/// `record`ed, adds the flow to the mean's sums with `average`.
fn step(level: &Level, state: &mut State, threads: usize, record: bool, average: bool) -> [f64; 6] {
    let places = &level.places;
    let [nx, ny, nz] = places.cells;
    let plane = nx * ny;
    let count = places.count();
    let work = nz - 2;
    let threads = threads.min(count / CELLS_PER_THREAD).clamp(1, work);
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
            let (my_taken, rest) = std::mem::take(&mut taken).split_at_mut(planes.len());
            taken = rest;
            parts.push(Part {
                first_wall: state.planes[planes.start],
                planes,
                f,
                back: mine,
                sums: my_sums,
                taken: my_taken,
            });
        }
        let last = parts.pop();
        std::thread::scope(|scope| {
            for part in parts {
                scope.spawn(move || step_part(level, part, record));
            }
            if let Some(part) = last {
                step_part(level, part, record);
            }
        });
    }
    state.odd = !state.odd;
    // Plane after plane, so that the sum does not depend on the threads.
    let mut total = [0.0; 6];
    for part in &taken {
        for (sum, value) in total.iter_mut().zip(part) {
            *sum += value;
        }
    }
    total
}

/// Steps a thread's planes.
fn step_part(level: &Level, mut part: Part<'_>, record: bool) {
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
        for y in 1..ny - 1 {
            let mut x = 1;
            while x < nx - 1 {
                let len = LANES.min(nx - 1 - x);
                let cell = x + nx * (y + ny * z);
                let kinds = &level.kinds[cell..cell + len];
                let local = x + nx * y + k * plane;
                x += len;
                if kinds.iter().all(|kind| *kind == SKIP) {
                    continue;
                }
                let plain = len == LANES && kinds.iter().all(|kind| *kind == FLUID);
                let mut m = [Lanes::ZERO; Q];
                for (i, lanes) in m.iter_mut().enumerate() {
                    let from = local.wrapping_add_signed(shift[i]);
                    lanes.0[..len].copy_from_slice(&part.f[i][from..from + len]);
                }
                if plain {
                    let (drho, u) = collide(&mut m, &level.rates);
                    for (i, lanes) in m.iter().enumerate() {
                        let j = opposite(i);
                        let to = local.wrapping_add_signed(shift[j]);
                        part.f[j][to..to + LANES].copy_from_slice(&lanes.0);
                    }
                    if averaging {
                        for (lane, sum) in part.sums[local..local + LANES].iter_mut().enumerate() {
                            sum[0] += drho.0[lane];
                            for d in 0..3 {
                                sum[d + 1] += u[d].0[lane];
                            }
                        }
                    }
                    continue;
                }
                // What the walls send back in place of what arrives, and
                // nothing in the cells that are not stepped.
                for (lane, kind) in kinds.iter().enumerate() {
                    if *kind == SKIP {
                        m.iter_mut().for_each(|lanes| lanes.0[lane] = 0.0);
                    } else if *kind >= WALL {
                        let k = (*kind - WALL) as usize;
                        let wall = &level.walls[k];
                        let back = &part.back[k - part.first_wall];
                        for (i, q) in wall.q.iter().enumerate() {
                            if *q >= 0.0 {
                                m[opposite(i)].0[lane] = back[opposite(i)];
                            }
                        }
                    }
                }
                let before = m;
                let (drho, u) = collide(&mut m, &level.rates);
                for (lane, kind) in kinds.iter().enumerate() {
                    if *kind == SKIP {
                        continue;
                    }
                    let wall = kind.checked_sub(WALL).map(|k| k as usize);
                    let ghost = *kind == GHOST || wall.is_some_and(|k| level.walls[k].ghost);
                    let old: [f32; Q] = std::array::from_fn(|i| before[i].0[lane]);
                    let new: [f32; Q] = if ghost {
                        old
                    } else {
                        std::array::from_fn(|i| m[i].0[lane])
                    };
                    for (i, value) in new.iter().enumerate() {
                        let j = opposite(i);
                        part.f[j][(local + lane).wrapping_add_signed(shift[j])] = *value;
                    }
                    if averaging && !ghost {
                        let sum = &mut part.sums[local + lane];
                        sum[0] += drho.0[lane];
                        for d in 0..3 {
                            sum[d + 1] += u[d].0[lane];
                        }
                    }
                    let Some(index) = wall else {
                        continue;
                    };
                    let wall = &level.walls[index];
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
