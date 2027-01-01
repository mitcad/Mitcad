// SPDX-License-Identifier: MIT
//! The flow kept in the results: the velocity over the wind's speed and the
//! pressure coefficient of every box's cells, 16 bits each, and what they
//! are at a point.

use mitcad_vec3::Vec3;
use mitcad_voxel::VoxelGrid;

use crate::backend::Macro;
use crate::cpu::own_values;
use crate::tank::{Level, SKIP};

/// A velocity of the wind's speed is this many counts (up to 4 times it).
const SPEED_COUNTS: f64 = 8000.0;
/// A pressure coefficient of 1 is this many counts (up to 16).
const PRESSURE_COUNTS: f64 = 2000.0;
/// In place of a pressure: a cell inside a body.
pub const SOLID: i16 = i16::MIN;
/// In place of a pressure: a cell under a finer box, which has the flow.
pub const COVERED: i16 = i16::MIN + 1;

/// The most cells a result keeps whole: above it the finest box keeps the
/// mean of eight.
pub const MOST_CELLS: usize = 16_000_000;

/// A cell's velocity along the tunnel's axes and its pressure, in counts.
pub type Cell = [i16; 4];

/// A box's flow: the mean's and the last moment's.
#[derive(Clone, Debug, PartialEq)]
pub struct FieldBox {
    /// In the tunnel's coordinates (mm).
    pub grid: VoxelGrid,
    pub mean: Vec<Cell>,
    pub last: Vec<Cell>,
}

/// Which flow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum When {
    #[default]
    Mean,
    Last,
}

/// The flow in every box, the outermost first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub boxes: Vec<FieldBox>,
}

/// The flow at a point: the velocity over the wind's speed along the
/// tunnel's axes, and the pressure coefficient.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub velocity: Vec3,
    pub pressure: f64,
}

impl At {
    /// The speed over the wind's.
    pub fn speed(&self) -> f64 {
        mitcad_vec3::norm(self.velocity)
    }
}

fn counts(value: f64) -> i16 {
    // The two lowest numbers mark cells without a flow.
    value
        .round()
        .clamp(f64::from(i16::MIN + 2), f64::from(i16::MAX)) as i16
}

/// A cell's velocity over the wind's speed and its pressure coefficient;
/// still air for a cell without a flow.
pub fn value(cell: &Cell) -> At {
    let has = cell[3] > COVERED;
    At {
        velocity: [0, 1, 2].map(|d| f64::from(cell[d]) / SPEED_COUNTS),
        pressure: if has {
            f64::from(cell[3]) / PRESSURE_COUNTS
        } else {
            0.0
        },
    }
}

/// A box's cells in counts, from the density less 1 and the velocity in
/// cells per step at a wind of `speed`.
pub fn cells(
    level: &Level,
    covered: impl Fn([usize; 3]) -> bool + Sync,
    flow: &[Macro],
    speed: f64,
) -> Vec<Cell> {
    let own = level.places.cells.map(|c| c - 2 * level.margin);
    own_values(level, |here| {
        if level.kinds[level.place(here)] == SKIP {
            return [0, 0, 0, if covered(here) { COVERED } else { SOLID }];
        }
        let value = flow[here[0] + own[0] * (here[1] + own[1] * here[2])];
        let [drho, u, v, w] = value.map(f64::from);
        // The pressure is a third of the density in the lattice's units.
        let pressure = 2.0 / 3.0 * drho / (speed * speed);
        let velocity = |v: f64| counts(SPEED_COUNTS * v / speed);
        [
            velocity(u),
            velocity(v),
            velocity(w),
            counts(PRESSURE_COUNTS * pressure),
        ]
    })
}

impl FieldBox {
    fn cells(&self, when: When) -> &[Cell] {
        match when {
            When::Mean => &self.mean,
            When::Last => &self.last,
        }
    }

    /// Whether a point lies between the box's cell middles.
    fn holds(&self, p: Vec3) -> bool {
        (0..3).all(|d| {
            let t = (p[d] - self.grid.origin[d]) / self.grid.size;
            t >= 0.5 && t <= self.grid.cells[d] as f64 - 0.5
        })
    }

    /// The flow at a point between the cell middles: a body's cells count
    /// as still air for the velocity and not at all for the pressure. None
    /// when most of what is around the point is a body, or a finer box.
    fn at(&self, p: Vec3, when: When) -> Option<At> {
        let cells = self.cells(when);
        let grid = &self.grid;
        let mut low = [0usize; 3];
        let mut share = [0.0; 3];
        for d in 0..3 {
            let t = (p[d] - grid.origin[d]) / grid.size - 0.5;
            let whole = t.floor().clamp(0.0, grid.cells[d].saturating_sub(2) as f64);
            low[d] = whole as usize;
            share[d] = (t - whole).clamp(0.0, 1.0);
        }
        let mut velocity = [0.0; 3];
        let mut pressure = 0.0;
        let (mut open, mut body) = (0.0, 0.0);
        for corner in 0..8usize {
            let c = [corner & 1, corner >> 1 & 1, corner >> 2 & 1];
            let weight: f64 = (0..3)
                .map(|d| if c[d] == 1 { share[d] } else { 1.0 - share[d] })
                .product();
            let there = [0, 1, 2].map(|d| (low[d] + c[d]).min(grid.cells[d] - 1));
            let cell = cells[grid.cell_index(there)];
            match cell[3] {
                SOLID => body += weight,
                COVERED => {}
                value => {
                    open += weight;
                    pressure += weight * f64::from(value) / PRESSURE_COUNTS;
                    for d in 0..3 {
                        velocity[d] += weight * f64::from(cell[d]) / SPEED_COUNTS;
                    }
                }
            }
        }
        let known = open + body;
        if open < 1e-9 || open < 0.25 * known {
            return None;
        }
        Some(At {
            velocity: velocity.map(|v| v / known),
            pressure: pressure / open,
        })
    }
}

impl Field {
    /// A field of one box, `n` cells a side of size `h` about the origin,
    /// from a velocity and a pressure by position; none: a body. For a flow
    /// that is known without a solve.
    pub fn sampled(n: usize, h: f64, flow: impl Fn(Vec3) -> Option<(Vec3, f64)>) -> Self {
        let grid = VoxelGrid {
            origin: [-0.5 * n as f64 * h; 3],
            size: h,
            cells: [n; 3],
        };
        let mean: Vec<Cell> = (0..grid.cell_count())
            .map(|i| match flow(grid.cell_centre(grid.cell_coords(i))) {
                Some((u, p)) => [
                    counts(SPEED_COUNTS * u[0]),
                    counts(SPEED_COUNTS * u[1]),
                    counts(SPEED_COUNTS * u[2]),
                    counts(PRESSURE_COUNTS * p),
                ],
                None => [0, 0, 0, SOLID],
            })
            .collect();
        Self {
            boxes: vec![FieldBox {
                grid,
                last: mean.clone(),
                mean,
            }],
        }
    }

    /// The number of cells.
    pub fn cells(&self) -> usize {
        self.boxes.iter().map(|b| b.grid.cell_count()).sum()
    }

    /// The flow at a point of the tunnel, from the finest box that has it;
    /// none inside a body and outside the tunnel.
    pub fn at(&self, p: Vec3, when: When) -> Option<At> {
        let holding = self.boxes.iter().rev().find(|b| b.holds(p));
        let holding = match holding {
            Some(holding) => holding,
            // Within half a cell of the tunnel's sides.
            None => self.boxes.first().filter(|b| {
                (0..3).all(|d| {
                    let t = (p[d] - b.grid.origin[d]) / b.grid.size;
                    t >= 0.0 && t <= b.grid.cells[d] as f64
                })
            })?,
        };
        holding.at(p, when)
    }

    /// The size of the cells at a point (the finest box's outside).
    pub fn cell_size(&self, p: Vec3) -> f64 {
        self.boxes
            .iter()
            .rev()
            .find(|b| b.holds(p))
            .or(self.boxes.last())
            .map_or(1.0, |b| b.grid.size)
    }

    /// Keeps the mean of eight of the finest box's cells when the boxes
    /// have more than `most`.
    pub fn thin(&mut self, most: usize) {
        if self.cells() <= most {
            return;
        }
        let Some(finest) = self.boxes.last_mut() else {
            return;
        };
        let old = finest.grid;
        let grid = VoxelGrid {
            origin: old.origin,
            size: 2.0 * old.size,
            cells: old.cells.map(|c| c / 2),
        };
        let halved = |cells: &[Cell]| -> Vec<Cell> {
            (0..grid.cell_count())
                .map(|index| {
                    let at = grid.cell_coords(index);
                    let mut sum = [0i32; 4];
                    let mut count = 0;
                    for corner in 0..8usize {
                        let c = [corner & 1, corner >> 1 & 1, corner >> 2 & 1];
                        let cell = cells[old.cell_index([0, 1, 2].map(|d| 2 * at[d] + c[d]))];
                        if cell[3] > COVERED {
                            count += 1;
                            for (s, v) in sum.iter_mut().zip(cell) {
                                *s += i32::from(v);
                            }
                        }
                    }
                    if count < 4 {
                        [0, 0, 0, SOLID]
                    } else {
                        sum.map(|s| (s / count) as i16)
                    }
                })
                .collect()
        };
        finest.mean = halved(&finest.mean);
        finest.last = halved(&finest.last);
        finest.grid = grid;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A field of one box, `n` cells a side of size `h` about the origin,
    /// from a velocity and a pressure by position; none: a body.
    pub(crate) fn of(n: usize, h: f64, flow: impl Fn(Vec3) -> Option<(Vec3, f64)>) -> Field {
        Field::sampled(n, h, flow)
    }

    #[test]
    fn a_linear_flow_is_read_back() {
        let field = of(10, 0.5, |p| {
            Some(([0.1 * p[0], 1.0, -0.2 * p[2]], 0.3 * p[1]))
        });
        let at = field.at([0.3, -0.4, 1.1], When::Mean).expect("a flow");
        assert!((at.velocity[0] - 0.03).abs() < 2e-4);
        assert!((at.velocity[2] + 0.22).abs() < 2e-4);
        assert!((at.pressure + 0.12).abs() < 1e-3);
        assert_eq!(field.at([9.0, 0.0, 0.0], When::Mean), None);
    }

    #[test]
    fn a_body_stops_the_air_and_leaves_the_pressure() {
        let field = of(8, 1.0, |p| (p[0] < 0.0).then_some(([1.0, 0.0, 0.0], 0.5)));
        let beside = field.at([-0.25, 0.0, 0.0], When::Last).expect("a flow");
        assert!((beside.velocity[0] - 0.75).abs() < 1e-3);
        assert!((beside.pressure - 0.5).abs() < 1e-3);
        assert_eq!(field.at([1.0, 0.0, 0.0], When::Last), None);
    }

    #[test]
    fn a_large_field_is_thinned() {
        let mut field = of(8, 1.0, |p| Some(([p[0] / 8.0, 0.0, 0.0], 0.0)));
        field.thin(100);
        assert_eq!(field.cells(), 64);
        let at = field.at([1.0, 0.0, 0.0], When::Mean).expect("a flow");
        assert!((at.velocity[0] - 0.125).abs() < 1e-3);
    }
}
