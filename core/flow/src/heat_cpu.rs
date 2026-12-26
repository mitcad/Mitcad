// SPDX-License-Identifier: MIT
//! The heat stepped on the CPU's cores beside the flow (mitcad#6431, the
//! scheme in [`crate::heat`]): in each step of a box its temperatures first,
//! by the air's last velocities, then its flow, lifted by the new ones.

use crate::backend::{Heat, Macro};
use crate::collide::Push as Pushed;
use crate::cpu::{Cpu, threads_for};
use crate::error::FlowError;
use crate::heat::{Beyond, Push, WarmTank, stepped, strides};
use crate::lanes::{Eight, LANES, Lanes};
use crate::tank::{Explode, Level, SKIP};

/// A box's heat.
struct Warm {
    /// The temperatures now (`t[usize::from(odd)]`) and of the step before.
    t: [Vec<f32>; 2],
    odd: bool,
    /// The velocity, and the number of the cell's zone.
    air: Vec<Macro>,
    /// The heat out of the finer box inside since the last step.
    seams: Vec<f32>,
    /// The sums of the mean.
    sums: Vec<f32>,
    strides: [isize; 6],
}

/// Every box's.
pub(crate) struct Warmth<'t> {
    tank: &'t WarmTank,
    levels: Vec<Warm>,
    pushes: Vec<Push>,
}

/// What a flow step takes from the heat.
pub(crate) struct Pushing<'a> {
    t: &'a [f32],
    lift: [f32; 3],
    pushes: &'a [Push],
}

impl Pushing<'_> {
    /// The push of the cells from `cell` on; `air` holds their zones.
    #[inline(always)]
    pub(crate) fn of<V: Eight>(&self, cell: usize, air: &[Macro]) -> Pushed<V> {
        let len = air.len();
        let mut along = [[0.0f32; LANES]; 3];
        let mut resistance = [0.0f32; LANES];
        let mut resists = false;
        for lane in 0..len {
            let warm = self.t[cell + lane];
            for d in 0..3 {
                along[d][lane] = self.lift[d] * warm;
            }
            let zone = air[lane][3];
            if zone > 0.0 {
                let push = &self.pushes[zone as usize - 1];
                for d in 0..3 {
                    along[d][lane] += push.along[d];
                }
                resistance[lane] = push.resistance;
                resists |= push.resistance > 0.0;
            }
        }
        Pushed {
            along: std::array::from_fn(|d| Lanes::load(&along[d])),
            resistance: resists.then(|| Lanes::load(&resistance)),
        }
    }
}

impl<'t> Warmth<'t> {
    fn new(tank: &'t WarmTank, first: &dyn Fn(usize) -> Vec<Macro>) -> Self {
        let levels = tank
            .heat
            .iter()
            .enumerate()
            .map(|(index, _)| {
                let t = tank.first_heat(index);
                Warm {
                    t: [t.clone(), t],
                    odd: false,
                    air: first(index),
                    seams: vec![0.0; tank.heat.get(index + 1).map_or(0, |h| h.seams.len())],
                    sums: Vec::new(),
                    strides: strides(&tank.tank.levels[index]),
                }
            })
            .collect();
        Self {
            tank,
            levels,
            pushes: tank.zones.iter().map(|zone| zone.push).collect(),
        }
    }

    /// Fills the places around the outermost box.
    pub fn edges(&mut self) {
        let warm = &mut self.levels[0];
        let t = &mut warm.t[usize::from(warm.odd)];
        for edge in &self.tank.heat[0].edges {
            let (place, from) = (edge.place as usize, edge.from as usize);
            match edge.beyond {
                Beyond::Copy => {
                    t[place] = t[from];
                    warm.air[place] = warm.air[from];
                }
                Beyond::Open => {
                    warm.air[place] = warm.air[from];
                    let along = warm.air[from][edge.face as usize / 2];
                    let leaves = if edge.face % 2 == 1 { along } else { -along } > 0.0;
                    t[place] = if leaves { t[from] } else { 0.0 };
                }
                Beyond::Wall(value) => t[place] = value,
            }
        }
    }

    /// Hands box `outer`'s air to the ghost cells of the box inside it, along
    /// its slopes ([`crate::cpu`], `explode`).
    pub fn explode(&mut self, outer: usize, ghosts: &[Explode]) {
        let (around, inside) = self.levels.split_at_mut(outer + 1);
        let (from, to) = (&around[outer], &mut inside[0]);
        let t = &from.t[usize::from(from.odd)];
        let into = &mut to.t[usize::from(to.odd)];
        for entry in ghosts {
            let place = entry.outer as usize;
            let ghost = entry.ghost as usize;
            let read = |at: usize| [from.air[at][0], from.air[at][1], from.air[at][2], t[at]];
            let mut value = read(place);
            for d in 0..3 {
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
                let step = from.strides[2 * d + 1];
                let a = read(if lower {
                    place.wrapping_add_signed(-step)
                } else {
                    place
                });
                let b = read(if upper {
                    place.wrapping_add_signed(step)
                } else {
                    place
                });
                for (v, (a, b)) in value.iter_mut().zip(a.iter().zip(&b)) {
                    *v += share * (b - a);
                }
            }
            into[ghost] = value[3];
            to.air[ghost][..3].copy_from_slice(&value[..3]);
        }
    }

    /// One step of a box's temperatures.
    pub fn step(&mut self, index: usize, threads: usize, average: bool) {
        let heat = &self.tank.heat[index];
        let level = &self.tank.tank.levels[index];
        let (around, inside) = self.levels.split_at_mut(index);
        let warm = &mut inside[0];
        let [even, odd] = &mut warm.t;
        let (old, new) = if warm.odd {
            (&*odd, even)
        } else {
            (&*even, odd)
        };
        if let Some(outer) = around.last_mut() {
            for (sum, seam) in outer.seams.iter_mut().zip(&heat.seams) {
                *sum += heat.seam(seam, &warm.strides, old, &warm.air);
            }
        }
        let plane = level.places.cells[0] * level.places.cells[1];
        let planes = level.places.cells[2];
        let threads = threads_for(threads, new.len(), planes);
        let (strides, air, seams) = (&warm.strides, &warm.air, &warm.seams);
        if average && warm.sums.is_empty() {
            warm.sums = vec![0.0; new.len()];
        }
        let chunk = planes.div_ceil(threads) * plane;
        std::thread::scope(|scope| {
            let mut sums = average.then(|| warm.sums.chunks_mut(chunk));
            for (part, cells) in new.chunks_mut(chunk).enumerate() {
                let sums = sums.as_mut().and_then(Iterator::next);
                scope.spawn(move || {
                    let first = part * chunk;
                    for (offset, value) in cells.iter_mut().enumerate() {
                        *value = heat.next(first + offset, strides, old, air, seams);
                    }
                    if let Some(sums) = sums {
                        for (sum, value) in sums.iter_mut().zip(cells.iter()) {
                            *sum += *value;
                        }
                    }
                });
            }
        });
        warm.seams.fill(0.0);
        warm.odd = !warm.odd;
    }

    /// What box `index`'s flow step takes, and the air it leaves.
    pub fn pushing(&mut self, index: usize) -> (Pushing<'_>, &mut [Macro]) {
        let warm = &mut self.levels[index];
        (
            Pushing {
                t: &warm.t[usize::from(warm.odd)],
                lift: self.tank.heat[index].lift,
                pushes: &self.pushes,
            },
            &mut warm.air,
        )
    }

    pub fn restart_mean(&mut self) {
        for warm in &mut self.levels {
            warm.sums.fill(0.0);
        }
    }
}

impl<'t> Cpu<'t> {
    /// A tank with heat, stepped by at most `threads` threads.
    pub fn warm(tank: &'t WarmTank, threads: usize) -> Self {
        let mut cpu = Self::new(&tank.tank, threads);
        let warmth = Warmth::new(tank, &|index| tank.first_air(index, cpu.populations(index)));
        cpu.warmth = Some(warmth);
        cpu
    }

    fn warmth(&mut self) -> Result<&mut Warmth<'t>, FlowError> {
        self.warmth
            .as_mut()
            .ok_or_else(|| FlowError::Setup("this flow carries no heat".to_owned()))
    }
}

impl Heat for Cpu<'_> {
    fn exchanged(&mut self) -> Result<Vec<[f32; 4]>, FlowError> {
        let warmth = self.warmth()?;
        let finest = warmth.levels.len() - 1;
        let warm = &warmth.levels[finest];
        Ok(warmth.tank.heat[finest].exchanged(&warm.strides, &warm.t[usize::from(warm.odd)]))
    }

    fn zone_air(&mut self) -> Result<Vec<Vec<Macro>>, FlowError> {
        let warmth = self.warmth()?;
        let finest = warmth.levels.len() - 1;
        let air = &warmth.levels[finest].air;
        Ok(warmth
            .tank
            .zones
            .iter()
            .map(|zone| zone.cells.iter().map(|cell| air[*cell as usize]).collect())
            .collect())
    }

    fn adjust(&mut self, shifts: &[f32], pushes: &[Push]) -> Result<(), FlowError> {
        let warmth = self.warmth()?;
        let finest = warmth.levels.len() - 1;
        let warm = &mut warmth.levels[finest];
        let heat = &warmth.tank.heat[finest];
        let t = &mut warm.t[usize::from(warm.odd)];
        for own in &heat.cells[..heat.solids] {
            t[own.cell as usize] += shifts[own.body as usize];
        }
        warmth.pushes.copy_from_slice(pushes);
        Ok(())
    }

    fn warm_now(&mut self, level: usize) -> Result<Vec<f32>, FlowError> {
        let warmth = self.warmth()?;
        let warm = &warmth.levels[level];
        Ok(own_values(
            &warmth.tank.tank.levels[level],
            &warm.t[usize::from(warm.odd)],
            1.0,
        ))
    }

    fn warm_mean(&mut self, level: usize) -> Result<Vec<f32>, FlowError> {
        let averaged = self.averaged();
        if averaged == 0 {
            return self.warm_now(level);
        }
        let warmth = self.warmth()?;
        Ok(own_values(
            &warmth.tank.tank.levels[level],
            &warmth.levels[level].sums,
            1.0 / averaged as f32,
        ))
    }
}

/// The values of a box's own cells.
pub(crate) fn own_values(level: &Level, values: &[f32], scale: f32) -> Vec<f32> {
    let own = level.places.cells.map(|c| c - 2 * level.margin);
    let mut out = Vec::with_capacity(own[0] * own[1] * own[2]);
    for z in 0..own[2] {
        for y in 0..own[1] {
            let row = level.place([0, y, z]);
            out.extend(values[row..row + own[0]].iter().map(|v| v * scale));
        }
    }
    out
}

/// The fastest air of a box's own cells, in cells per step.
pub(crate) fn fastest(level: &Level, now: &[Macro]) -> f32 {
    let own = level.places.cells.map(|c| c - 2 * level.margin);
    let mut most = 0.0f32;
    for (index, [_, u, v, w]) in now.iter().enumerate() {
        let here = [
            index % own[0],
            index / own[0] % own[1],
            index / (own[0] * own[1]),
        ];
        let place = level.place(here);
        if level.kinds[place] != SKIP && stepped(level, place) {
            most = most.max(u * u + v * v + w * w);
        }
    }
    most.sqrt()
}
