// SPDX-License-Identifier: MIT
//! The heat stepped on the CPU's cores beside the flow (mitcad#6431, the
//! scheme in [`crate::heat`]): in each step of a box its temperatures first,
//! by the air's last velocities, then its flow, lifted by the new ones.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::backend::{Heat, Macro};
use crate::collide::Push as Pushed;
use crate::cpu::{Cpu, Tear, eight, eight_mut, threads_for};
use crate::error::FlowError;
use crate::heat::{AIR, Beyond, DEAD, HeatLevel, Push, WarmTank, stepped, strides};
use crate::lanes::{Base, Eight, LANES, Lanes};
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
        // The air's lift alone in most cells.
        if air.iter().all(|air| air[3] <= 0.0) {
            let warm: Lanes<V> = if len == LANES {
                Lanes::load(eight(&self.t[cell..cell + LANES]))
            } else {
                let mut warm = [0.0f32; LANES];
                warm[..len].copy_from_slice(&self.t[cell..cell + len]);
                Lanes::load(&warm)
            };
            let [x, y, z] = self.lift;
            return Pushed {
                along: [x * warm, y * warm, z * warm],
                resistance: None,
            };
        }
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
    /// The first heat beside the first `flow`; [`FlowError::Cancelled`] once
    /// `stopped` says so, asked at each box and each plane of its air
    /// (mitcad#7126).
    pub(crate) fn new(
        tank: &'t WarmTank,
        flow: &Cpu<'_>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Self, FlowError> {
        let mut levels = Vec::with_capacity(tank.heat.len());
        for index in 0..tank.heat.len() {
            if stopped() {
                return Err(FlowError::Cancelled);
            }
            let t = tank.first_heat(index);
            let air = tank
                .first_air_until(index, flow.populations(index), stopped)
                .ok_or(FlowError::Cancelled)?;
            levels.push(Warm {
                t: [t.clone(), t],
                odd: false,
                air,
                seams: vec![0.0; tank.heat.get(index + 1).map_or(0, |h| h.seams.len())],
                sums: Vec::new(),
                strides: strides(&tank.tank.levels[index]),
            });
        }
        Ok(Self {
            tank,
            levels,
            pushes: tank.zones.iter().map(|zone| zone.push).collect(),
        })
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

    /// One step of a box's temperatures; false when `tear`, looked at at each
    /// plane of cells, stopped it halfway (mitcad#7126).
    pub(crate) fn step(
        &mut self,
        index: usize,
        threads: usize,
        average: bool,
        tear: Option<Tear<'_>>,
    ) -> bool {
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
        let before = Before {
            heat,
            level,
            strides: &warm.strides,
            t: old,
            air: &warm.air,
            seams: &warm.seams,
        };
        if average && warm.sums.is_empty() {
            warm.sums = vec![0.0; new.len()];
        }
        let chunk = planes.div_ceil(threads) * plane;
        let torn = AtomicBool::new(false);
        let parts = new.len().div_ceil(chunk);
        std::thread::scope(|scope| {
            let torn = &torn;
            let mut sums = average.then(|| warm.sums.chunks_mut(chunk));
            for (part, cells) in new.chunks_mut(chunk).enumerate() {
                let sums = sums.as_mut().and_then(Iterator::next);
                let work = move || {
                    for (z, row) in cells.chunks_mut(plane).enumerate() {
                        if tear.is_some_and(|tear| tear.now()) {
                            torn.store(true, Ordering::Relaxed);
                            return;
                        }
                        step_part(&before, part * chunk + z * plane, row);
                    }
                    if let Some(sums) = sums {
                        for (sum, value) in sums.iter_mut().zip(cells.iter()) {
                            *sum += *value;
                        }
                    }
                };
                // The last part is this thread's own, as in the flow's step: a
                // small box has no other, and starting a thread takes longer
                // than its step (mitcad#7178).
                if part + 1 == parts {
                    work();
                } else {
                    scope.spawn(work);
                }
            }
        });
        if torn.into_inner() {
            return false;
        }
        warm.seams.fill(0.0);
        warm.odd = !warm.odd;
        true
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

/// What a box's temperatures are stepped from.
#[derive(Clone, Copy)]
struct Before<'a> {
    heat: &'a HeatLevel,
    level: &'a Level,
    strides: &'a [isize; 6],
    t: &'a [f32],
    air: &'a [Macro],
    seams: &'a [f32],
}

/// Steps a thread's planes, from place `first` on, in the widest registers the
/// processor has.
fn step_part(before: &Before<'_>, first: usize, cells: &mut [f32]) {
    // Places that are not stepped keep what they hold.
    cells.copy_from_slice(&before.t[first..first + cells.len()]);
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx") {
        // SAFETY: the processor has AVX.
        unsafe { step_wide(before, first, cells) };
        return;
    }
    step_rows::<Base>(before, first, cells);
}

/// [`step_rows`] compiled for AVX.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx")]
fn step_wide(before: &Before<'_>, first: usize, cells: &mut [f32]) {
    step_rows::<crate::lanes::Wide>(before, first, cells);
}

/// Steps a thread's rows, eight air cells at once.
#[inline(always)]
fn step_rows<V: Eight>(before: &Before<'_>, first: usize, cells: &mut [f32]) {
    let Before {
        heat,
        level,
        strides,
        t,
        air,
        seams,
    } = *before;
    let [nx, ny, nz] = level.places.cells;
    // The layers around a box have no cells of their own.
    let margin = level.margin;
    let plane = nx * ny;
    for (k, values) in cells.chunks_mut(plane).enumerate() {
        let z = first / plane + k;
        if z < margin || z >= nz - margin {
            continue;
        }
        for y in margin..ny - margin {
            let mut x = margin;
            while x < nx - margin {
                let len = LANES.min(nx - margin - x);
                let at = x + nx * y;
                let cell = at + plane * z;
                x += len;
                let kinds = &heat.kinds[cell..cell + len];
                // No closures around the registers: they are compiled without
                // what `step_wide` may use.
                if len == LANES {
                    let plain = kinds.iter().all(|kind| *kind == AIR);
                    let records = if plain {
                        None
                    } else {
                        heat.records::<V>(kinds)
                    };
                    if plain || records.is_some() {
                        let next = heat.next_eight::<V>(cell, strides, t, air, records.as_ref());
                        next.store(eight_mut(&mut values[at..at + LANES]));
                        continue;
                    }
                }
                for (lane, kind) in kinds.iter().enumerate() {
                    if *kind != DEAD {
                        values[at + lane] = heat.next(cell + lane, strides, t, air, seams);
                    }
                }
            }
        }
    }
}

impl<'t> Cpu<'t> {
    /// A tank with heat, stepped by at most `threads` threads.
    pub fn warm(tank: &'t WarmTank, threads: usize) -> Self {
        match Self::warm_until(tank, threads, None) {
            Ok(cpu) => cpu,
            Err(_) => unreachable!("only a stop flag ends it early"),
        }
    }

    /// [`Cpu::warm`] that looks at `stop` while it fills the boxes' flow and
    /// heat, and then before each box's step, as [`Cpu::new_until`] does
    /// (mitcad#7126).
    pub fn warm_until(
        tank: &'t WarmTank,
        threads: usize,
        stop: Option<&'t AtomicBool>,
    ) -> Result<Self, FlowError> {
        let mut cpu = Self::new_until(&tank.tank, threads, stop)?;
        let stopped = || stop.is_some_and(|flag| flag.load(Ordering::Relaxed));
        let warmth = Warmth::new(tank, &cpu, &stopped)?;
        cpu.warmth = Some(warmth);
        Ok(cpu)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cooling::nothing;
    use crate::heat::{Part, WarmLayout, WarmSide};
    use crate::lanes::plain;
    use crate::tank::{Layout, Side, Start};

    fn rows<V: Eight>(before: &Before<'_>) -> Vec<f32> {
        let mut cells = before.t.to_vec();
        step_rows::<V>(before, 0, &mut cells);
        cells
    }

    /// Eight cells stepped at once are as warm as each stepped alone, whatever
    /// the registers: beside open, held and joined sides, a body and a finer
    /// box (mitcad#7178).
    #[test]
    fn eight_cells_are_as_warm_as_each_alone() {
        let wind = [0.05, 0.01, 0.0];
        let [a, b, c, d] = [
            [8.0, 5.0, 5.0],
            [11.0, 5.0, 5.0],
            [8.0, 8.0, 5.0],
            [8.0, 5.0, 8.0],
        ];
        let bodies = [vec![[a, c, b], [a, b, d], [a, d, c], [b, c, d]]];
        let tank = WarmTank::new(WarmLayout {
            layout: Layout {
                origin: [0.0; 3],
                size: 1.0,
                cells: [20, 12, 12],
                boxes: vec![([4, 3, 3], [14, 9, 9])],
                sides: [
                    [Side::Far(wind), Side::Outlet],
                    [Side::still(), Side::still()],
                    [Side::Periodic, Side::Periodic],
                ],
                viscosity: 0.05,
                bodies: &nothing,
                start: Start::Uniform(wind),
                centre: [0.0; 3],
            },
            bodies: &bodies,
            parts: vec![Part {
                ratio: 0.05,
                source: 1.0,
                held: None,
            }],
            places: Vec::new(),
            sides: [
                [WarmSide::Open; 2],
                [WarmSide::Held(5.0), WarmSide::Insulated],
                [WarmSide::Periodic; 2],
            ],
            alpha: 0.07,
            lift: [0.0; 3],
            ambient: 293.15,
        })
        .expect("a tank");
        assert!(tank.counts[0] > 0, "the body has no cells");
        // Rough values, some of them zero.
        let rough = |k: usize, turn: f64| -> f32 {
            if k.is_multiple_of(7) {
                0.0
            } else {
                (k as f64 * turn).sin() as f32
            }
        };
        let (mut plain_eights, mut record_eights) = (0, 0);
        for (index, heat) in tank.heat.iter().enumerate() {
            let level = &tank.tank.levels[index];
            let count = level.places.count();
            let t: Vec<f32> = (0..count).map(|k| 30.0 * rough(k, 0.7)).collect();
            let air: Vec<Macro> = (0..count)
                .map(|k| [0.9, 1.7, 2.3].map(|turn| 0.05 * rough(k, turn)))
                .map(|[u, v, w]| [u, v, w, 0.0])
                .collect();
            let seams = tank
                .heat
                .get(index + 1)
                .map_or(0, |inner| inner.seams.len());
            let seams: Vec<f32> = (0..seams).map(|k| rough(k, 1.3)).collect();
            let strides = strides(level);
            let before = Before {
                heat,
                level,
                strides: &strides,
                t: &t,
                air: &air,
                seams: &seams,
            };
            let expected: Vec<f32> = (0..count)
                .map(|cell| heat.next(cell, &strides, &t, &air, &seams))
                .collect();
            assert!(expected != t);
            assert!(rows::<plain::Array>(&before) == expected, "box {index}");
            assert!(rows::<Base>(&before) == expected, "box {index}");
            #[cfg(target_arch = "x86_64")]
            if std::arch::is_x86_feature_detected!("avx") {
                assert!(
                    rows::<crate::lanes::Wide>(&before) == expected,
                    "box {index}"
                );
            }
            // In two threads' parts.
            let mut cells = vec![0.0; count];
            let cut = 5 * level.places.cells[0] * level.places.cells[1];
            let (low, high) = cells.split_at_mut(cut);
            step_part(&before, 0, low);
            step_part(&before, cut, high);
            assert!(cells == expected, "box {index} in two parts");
            for kinds in heat.kinds.windows(LANES) {
                plain_eights += usize::from(kinds.iter().all(|kind| *kind == AIR));
                record_eights += usize::from(heat.records::<Base>(kinds).is_some());
            }
        }
        assert!(plain_eights > 0 && record_eights > 0);
    }
}
