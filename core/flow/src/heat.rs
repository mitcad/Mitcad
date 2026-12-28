// SPDX-License-Identifier: MIT
//! The temperature carried by the air and conducted in the bodies
//! (mitcad#6431), on the flow's own cells.
//!
//! - **One temperature a cell**, stepped by finite volumes beside the
//!   lattice's populations (a hybrid scheme: Lallemand and Luo, Phys. Rev. E
//!   68 (2003) 036706). What crosses a face leaves one cell and enters the
//!   other, so heat is neither lost nor made. The air's part is limited as
//!   Koren does ("A robust upwind discretization method for advection,
//!   diffusion and source terms", 1993), so no cell gets hotter than what
//!   heats it.
//! - **Bodies** conduct from cell to cell; between two cells the resistances
//!   along the way add up (Patankar, "Numerical Heat Transfer and Fluid Flow",
//!   1980, ch. 4), with the wall where the body's surface cuts the way, not
//!   halfway: air on one side, body on the other, and the air in a gap narrower
//!   than a cell.
//! - **Finer boxes**: the heat through a box's side is counted by its fine cells
//!   and handed to the cells outside as it was (Berger and Colella, J. Comput.
//!   Phys. 82 (1989) 64-84).
//! - **Steady**: only the end counts. A body has no heat capacity of its own
//!   (it would take minutes to warm up, the air passes in a second): each of
//!   its cells takes the largest step that is stable, and [`shifts`] moves
//!   whole bodies to where their heat balance is.
//! - **Radiation** leaves to the surroundings by what each piece of surface
//!   sees of them ([`crate::sight`]).
//!
//! Temperatures are kelvins over the surrounding air's. Heat is counted in what
//! warms a cell of air by a kelvin.

use std::cell::RefCell;

use mitcad_vec3::Vec3;
use mitcad_voxel::VoxelGrid;

use crate::backend::Macro;
use crate::cpu::eight;
use crate::cuts::{Links, cells_of, mend, shut_in};
use crate::error::FlowError;
use crate::lanes::{Eight, LANES, Lanes};
use crate::lattice::{Q, index_of};
use crate::openings::Place;
use crate::tank::{Cuts, Layout, Level, SKIP, Tank, WALL};

/// The steps to a cell's six neighbours.
pub const FACES: [[i32; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];

/// A cell whose temperature is not stepped here.
pub const DEAD: u32 = 0;
/// Air among air.
pub const AIR: u32 = 1;
/// Cells from here on have a record of their own: the number less this is
/// its place in [`HeatLevel::cells`].
pub const OWN: u32 = 2;

/// A record's bits: one for each face from these on, and two of the cell's.
pub const FLOWS: u32 = 0;
/// The cell behind the neighbour is air the limiter can read.
pub const FAR: u32 = 6;
/// The finer box lies there: its heat comes from the register.
pub const SEAM: u32 = 12;
pub const SOLID: u32 = 1 << 18;
pub const HELD: u32 = 1 << 19;
/// A body's face to the air (or to a held wall).
pub const AIRY: u32 = 20;
/// A body's face to another body.
pub const TOUCH: u32 = 26;

/// The least share of a cell between the air's middle and a wall.
const NEAREST: f64 = 0.05;
/// A gap between two bodies' cells under this share of a cell is none.
const GAP: f64 = 0.01;
/// A body's cell takes this much more than the largest step that is stable.
const SLOWER: f64 = 1.1;

/// A cell with more around it than air.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HeatCell {
    pub cell: u32,
    pub bits: u32,
    /// Its body, for a [`SOLID`] one.
    pub body: u32,
    /// The register of its [`SEAM`].
    pub seam: u32,
    /// The heat a kelvin drives through each face in a step.
    pub through: [f32; 6],
    /// The heat made in it in a step.
    pub source: f32,
    /// What it radiates in a step, over the fourth powers of its kelvins less
    /// the surroundings'.
    pub loss: f32,
    pub capacity: f32,
}

/// The words of a record on the GPU (`heat_header.wgsl`).
pub const CELL_WORDS: usize = 13;

/// A piece of a finer box's side as large as one outer cell: the lowest of its
/// four fine cells, and the face they turn outward.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seam {
    pub cell: u32,
    pub face: u32,
}

/// What a place around the outermost box holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Beyond {
    /// What `from` has, on the opposite side.
    Copy,
    /// The surrounding air where it comes in, the leaving air where it goes
    /// out.
    Open,
    /// A wall of this temperature.
    Wall(f32),
}

/// A place around the outermost box, beside cell `from` over its `face`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Edge {
    pub place: u32,
    pub from: u32,
    pub face: u32,
    pub beyond: Beyond,
}

/// The heat of a side of the outermost box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WarmSide {
    Open,
    Periodic,
    Insulated,
    /// Kelvins over the surroundings.
    Held(f64),
}

/// A box's part of the heat.
pub struct HeatLevel {
    /// By place: [`DEAD`], [`AIR`] or a record.
    pub kinds: Vec<u32>,
    /// The bodies' cells first.
    pub cells: Vec<HeatCell>,
    /// How many of them are.
    pub solids: usize,
    /// This box's sides, in the order of the registers of the box around it.
    pub seams: Vec<Seam>,
    pub edges: Vec<Edge>,
    /// The air's diffusivity in its cells squared per step.
    pub alpha: f32,
    /// What a kelvin lifts the air by, in its cells per step squared.
    pub lift: [f32; 3],
    /// The surroundings' kelvins.
    pub ambient: f32,
}

/// What a body is made of and what heats it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    /// The air's conductivity over the body's.
    pub ratio: f64,
    /// The heat made in it in a step of the finest box.
    pub source: f64,
    /// Held at this many kelvins over the surroundings.
    pub held: Option<f64>,
}

/// A fan or a vent in the finest box.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    /// Its cells that are stepped: the box's layers around its own cells hold
    /// copies, or nothing, and are no part of its flow.
    pub cells: Vec<u32>,
    /// Where its flow is counted to.
    pub along: Vec3,
    /// The cells along the way through it, in the mean.
    pub layers: f64,
    /// Its force on the air at the start, and its resistance.
    pub push: Push,
}

/// What a zone does to its air: cells per step squared, and the share of the
/// speed squared it takes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Push {
    pub along: [f32; 3],
    pub resistance: f32,
}

/// The most fans and vents.
pub const MOST_ZONES: usize = 16;

/// The bodies in the finest box's grid.
pub(crate) struct Shape {
    pub grid: VoxelGrid,
    /// Each cell's body from 1, 0 for none.
    pub owners: Vec<u32>,
    links: Links,
    pub zones: Vec<Vec<u32>>,
}

impl Shape {
    /// None once `stop` says so.
    fn of(
        grid: &VoxelGrid,
        bodies: &[Vec<[Vec3; 3]>],
        places: &[Place],
        stop: &dyn Fn() -> bool,
    ) -> Option<Self> {
        let (mut owners, mut links) = cells_of(grid, bodies, stop);
        if stop() {
            return None;
        }
        let mut zones: Vec<Vec<u32>> = Vec::with_capacity(places.len());
        for place in places {
            let mut cells = place.open(grid, &mut owners, &mut links);
            // Where two overlap the first has the cell.
            cells.retain(|cell| !zones.iter().any(|zone| zone.binary_search(cell).is_ok()));
            zones.push(cells);
        }
        // The air inside a closed case stays air: only cells on a face are
        // body (`cuts` closes a hollow, which no wind reaches).
        for cell in shut_in(&links) {
            if owners[cell] == 0 {
                owners[cell] = beside(grid, &owners, bodies, cell);
            }
        }
        let solid: Vec<bool> = owners.iter().map(|owner| *owner > 0).collect();
        mend(grid, &solid, &mut links, stop);
        (!stop()).then_some(Self {
            grid: *grid,
            owners,
            links,
            zones,
        })
    }

    fn cuts(&self) -> Cuts {
        Cuts {
            solid: self.owners.iter().map(|owner| *owner > 0).collect(),
            links: self
                .links
                .iter()
                .filter(|(cell, _)| self.owners[**cell] == 0)
                .map(|(cell, q)| (*cell, *q))
                .collect(),
        }
    }

    /// Where the way from a cell over a face meets a surface.
    fn wall(&self, cell: usize, face: usize) -> Option<f64> {
        let q = self.links.get(&cell)?[index_of(FACES[face])];
        (q >= 0.0).then(|| f64::from(q).min(1.0))
    }
}

/// The body a cell on a face belongs to: a neighbour's, else the first whose
/// box holds its middle.
fn beside(grid: &VoxelGrid, owners: &[u32], bodies: &[Vec<[Vec3; 3]>], cell: usize) -> u32 {
    let here = grid.cell_coords(cell);
    for i in (0..Q).filter(|i| *i != 13) {
        let c = crate::lattice::direction(i);
        let there = [0, 1, 2].map(|d| here[d] as i64 + i64::from(c[d]));
        if (0..3).all(|d| there[d] >= 0 && there[d] < grid.cells[d] as i64) {
            let owner = owners[grid.cell_index(there.map(|v| v as usize))];
            if owner > 0 {
                return owner;
            }
        }
    }
    let p = grid.cell_centre(here);
    let holds = |body: &Vec<[Vec3; 3]>| {
        let (low, high) = crate::cuts::extent(body.iter().flatten().copied());
        let room = 1e-3 * grid.size;
        (0..3).all(|d| p[d] >= low[d] - room && p[d] <= high[d] + room)
    };
    bodies
        .iter()
        .position(holds)
        .map_or(1, |index| index as u32 + 1)
}

/// What a tank with heat is laid out from; the layout's own bodies are not
/// asked.
pub struct WarmLayout<'a> {
    pub layout: Layout<'a>,
    /// The bodies in the tunnel (mm).
    pub bodies: &'a [Vec<[Vec3; 3]>],
    pub parts: Vec<Part>,
    /// The fans' and vents' places in the tunnel.
    pub places: Vec<Place>,
    pub sides: [[WarmSide; 2]; 3],
    /// In the finest cells squared per step.
    pub alpha: f64,
    /// In the finest cells per step squared.
    pub lift: Vec3,
    /// Kelvins.
    pub ambient: f64,
}

/// A tank whose air carries heat.
pub struct WarmTank {
    pub tank: Tank,
    pub heat: Vec<HeatLevel>,
    pub zones: Vec<Zone>,
    /// The cells of each body.
    pub counts: Vec<usize>,
    /// The heat a kelvin of each body drives into the air beside it.
    airy: Vec<f64>,
    /// The heat a kelvin between two touching bodies drives.
    touching: Vec<(u32, u32, f64)>,
    parts: Vec<Part>,
    pub(crate) shape: Shape,
}

impl WarmTank {
    pub fn new(warm: WarmLayout<'_>) -> Result<Self, FlowError> {
        Self::new_until(warm, &|| false)
    }

    /// [`WarmTank::new`] that ends with [`FlowError::Cancelled`] soon after
    /// `stop` says so (mitcad#7063): it looks where [`Tank::new_until`] does,
    /// while it finds the bodies in each box's cells, and at each plane of the
    /// cells' heat.
    pub fn new_until(warm: WarmLayout<'_>, stop: &dyn Fn() -> bool) -> Result<Self, FlowError> {
        let WarmLayout {
            layout,
            bodies,
            parts,
            places,
            sides,
            alpha,
            lift,
            ambient,
        } = warm;
        let kept: RefCell<Option<Shape>> = RefCell::new(None);
        let tank = {
            // The boxes are laid from the outermost, so the last is the finest.
            let cut = |grid: &VoxelGrid| {
                let shape = Shape::of(grid, bodies, &places, stop);
                // Stopped, the tank ends before it reads them.
                let cuts = shape.as_ref().map_or_else(
                    || Cuts {
                        solid: Vec::new(),
                        links: Links::new(),
                    },
                    Shape::cuts,
                );
                *kept.borrow_mut() = shape;
                cuts
            };
            let layout = Layout {
                bodies: &cut,
                ..layout
            };
            Tank::new_until(&layout, stop)?
        };
        let Some(shape) = kept.into_inner() else {
            return Err(FlowError::Setup("there is no box of cells".to_owned()));
        };
        let mut counts = vec![0usize; parts.len()];
        for owner in shape.owners.iter().filter(|owner| **owner > 0) {
            counts[*owner as usize - 1] += 1;
        }
        let finest = tank.levels.len() - 1;
        let mut heat: Vec<HeatLevel> = Vec::with_capacity(tank.levels.len());
        for (index, level) in tank.levels.iter().enumerate() {
            let steps = (1u64 << (finest - index)) as f64;
            let covered = tank.levels.get(index + 1).map(|inner| {
                let from = [0, 1, 2].map(|d| inner.low[d] / 2 + level.margin - level.low[d]);
                let own = inner.places.cells.map(|c| (c - 2 * inner.margin) / 2);
                (from, [0, 1, 2].map(|d| from[d] + own[d]))
            });
            heat.push(
                Making {
                    level,
                    outermost: index == 0,
                    shape: (index == finest).then_some(&shape),
                    covered,
                    sides,
                    parts: &parts,
                    counts: &counts,
                    alpha: alpha / steps,
                }
                .heat(lift.map(|v| (v * steps) as f32), ambient as f32, stop)?,
            );
        }
        for inner in 1..heat.len() {
            let (outer, rest) = heat.split_at_mut(inner);
            rest[0].seams = seams(
                &tank.levels[inner - 1],
                &mut outer[inner - 1],
                &tank.levels[inner],
            );
        }
        let bodies = &heat[finest];
        let mut airy = vec![0.0; parts.len()];
        let mut touching: Vec<(u32, u32, f64)> = Vec::new();
        let strides = strides(&tank.levels[finest]);
        for own in &bodies.cells[..bodies.solids] {
            for face in 0..6 {
                let through = f64::from(own.through[face]);
                if own.bits >> (AIRY + face as u32) & 1 == 1 {
                    airy[own.body as usize] += through;
                }
                if own.bits >> (TOUCH + face as u32) & 1 == 1 {
                    let there = (own.cell as usize).wrapping_add_signed(strides[face]);
                    let other = bodies.cells[(bodies.kinds[there] - OWN) as usize].body;
                    if own.body < other {
                        match touching
                            .iter_mut()
                            .find(|(a, b, _)| (*a, *b) == (own.body, other))
                        {
                            Some((_, _, sum)) => *sum += through,
                            None => touching.push((own.body, other, through)),
                        }
                    }
                }
            }
        }
        let size = shape.grid.size;
        let zones = places
            .iter()
            .zip(&shape.zones)
            .map(|(place, cells)| {
                let cells: Vec<u32> = cells
                    .iter()
                    .copied()
                    .filter(|cell| stepped(&tank.levels[finest], *cell as usize))
                    .collect();
                Zone {
                    along: place.normal,
                    layers: cells.len() as f64 * size * size / place.area,
                    push: Push::default(),
                    cells,
                }
            })
            .collect();
        Ok(Self {
            tank,
            heat,
            zones,
            counts,
            airy,
            touching,
            parts,
            shape,
        })
    }

    /// The first temperatures of a box: the held bodies' and walls'.
    pub fn first_heat(&self, index: usize) -> Vec<f32> {
        let level = &self.tank.levels[index];
        let heat = &self.heat[index];
        let mut first = vec![0.0; level.places.count()];
        for own in &heat.cells[..heat.solids] {
            if let Some(held) = self.parts[own.body as usize].held {
                first[own.cell as usize] = held as f32;
            }
        }
        for edge in &heat.edges {
            if let Beyond::Wall(value) = edge.beyond {
                first[edge.place as usize] = value;
            }
        }
        first
    }

    /// The first air of a box from its first populations: the velocity, and
    /// the number of the zone it is in from 1. It asks `stopped` at each plane
    /// of cells (mitcad#7126); none once it says so.
    pub fn first_air_until(
        &self,
        index: usize,
        first: &[f32],
        stopped: &dyn Fn() -> bool,
    ) -> Option<Vec<Macro>> {
        let level = &self.tank.levels[index];
        let plane = level.places.cells[0] * level.places.cells[1];
        let mut air = vec![[0.0f32; 4]; level.places.count()];
        for (z, cells) in air.chunks_mut(plane).enumerate() {
            if stopped() {
                return None;
            }
            for (cell, value) in (z * plane..).zip(cells) {
                if level.kinds[cell] != SKIP {
                    let f = std::array::from_fn(|i| first[level.places.leaving(false, cell, i)]);
                    let [_, u, v, w] = crate::cpu::macros_of(&f);
                    *value = [u, v, w, 0.0];
                }
            }
        }
        if index + 1 == self.tank.levels.len() {
            for (number, zone) in self.zones.iter().enumerate() {
                for cell in &zone.cells {
                    air[*cell as usize][3] = (number + 1) as f32;
                }
            }
        }
        Some(air)
    }

    /// The balance of every body from what its cells exchange
    /// ([`exchanged`]).
    pub fn balances(&self, cells: &[[f32; 4]]) -> Vec<Balance> {
        let mut out = vec![
            Balance {
                highest: f64::NEG_INFINITY,
                ..Balance::default()
            };
            self.parts.len()
        ];
        let heat = &self.heat[self.heat.len() - 1];
        for (own, [air, radiated, touch, warm]) in heat.cells.iter().zip(cells) {
            let body = &mut out[own.body as usize];
            body.air += f64::from(*air);
            body.radiated += f64::from(*radiated);
            body.touch += f64::from(*touch);
            body.sum += f64::from(*warm);
            body.highest = body.highest.max(f64::from(*warm));
            // What a kelvin more would radiate.
            let kelvin = f64::from(*warm) + f64::from(heat.ambient);
            body.slope += 4.0 * f64::from(own.loss) * kelvin.powi(3);
        }
        for ((body, count), part) in out.iter_mut().zip(&self.counts).zip(&self.parts) {
            body.mean = body.sum / (*count).max(1) as f64;
            if *count == 0 {
                body.highest = 0.0;
            }
            body.source = match part.held {
                None => part.source,
                Some(_) => body.air + body.radiated + body.touch,
            };
        }
        out
    }

    /// How far each body moves as a whole so that what it gives equals what is
    /// made in it, with the air as it is and the bodies touching: the
    /// linear system of their balances, by elimination.
    pub fn shifts(&self, balances: &[Balance]) -> Vec<f32> {
        let n = self.parts.len();
        let mut rows = vec![vec![0.0f64; n + 1]; n];
        for (k, body) in balances.iter().enumerate() {
            if self.parts[k].held.is_some() || self.counts[k] == 0 {
                rows[k][k] = 1.0;
                continue;
            }
            rows[k][k] = self.airy[k] + body.slope;
            rows[k][n] = body.source - body.air - body.radiated - body.touch;
        }
        for (a, b, through) in &self.touching {
            for (here, there) in [(*a as usize, *b as usize), (*b as usize, *a as usize)] {
                if self.parts[here].held.is_none() {
                    rows[here][here] += through;
                    rows[here][there] -= through;
                }
            }
        }
        for k in 0..n {
            let best = (k..n)
                .max_by(|a, b| rows[*a][k].abs().total_cmp(&rows[*b][k].abs()))
                .unwrap_or(k);
            rows.swap(k, best);
            let pivot = rows[k][k];
            if pivot.abs() < 1e-30 {
                // A body with nothing around it that takes its heat.
                rows[k][k] = 1.0;
                rows[k][n] = 0.0;
                continue;
            }
            let row = rows[k].clone();
            for other in rows.iter_mut().skip(k + 1) {
                let share = other[k] / pivot;
                if share != 0.0 {
                    for (value, of) in other.iter_mut().zip(&row) {
                        *value -= share * of;
                    }
                }
            }
        }
        let mut shifts = vec![0.0f64; n];
        for k in (0..n).rev() {
            let known: f64 = (k + 1..n).map(|j| rows[k][j] * shifts[j]).sum();
            shifts[k] = (rows[k][n] - known) / rows[k][k];
        }
        shifts.into_iter().map(|v| v as f32).collect()
    }
}

/// A body's heat in a step, and its temperature.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Balance {
    /// Made in it (what a held one needs).
    pub source: f64,
    /// Given to the air, to the surroundings, and to bodies it touches.
    pub air: f64,
    pub radiated: f64,
    pub touch: f64,
    /// Kelvins over the surroundings.
    pub mean: f64,
    pub highest: f64,
    /// What a kelvin more would radiate, and its cells' temperatures added.
    pub(crate) slope: f64,
    pub(crate) sum: f64,
}

/// The steps between places along the faces.
pub(crate) fn strides(level: &Level) -> [isize; 6] {
    let [nx, ny, _] = level.places.cells;
    let (y, z) = (nx as isize, (nx * ny) as isize);
    [-1, 1, -y, y, -z, z]
}

/// Lays out a box's heat.
struct Making<'a> {
    level: &'a Level,
    outermost: bool,
    shape: Option<&'a Shape>,
    covered: Option<([usize; 3], [usize; 3])>,
    sides: [[WarmSide; 2]; 3],
    parts: &'a [Part],
    counts: &'a [usize],
    alpha: f64,
}

impl Making<'_> {
    fn owner(&self, cell: usize) -> u32 {
        self.shape.map_or(0, |shape| shape.owners[cell])
    }

    fn wall(&self, cell: usize, face: usize) -> Option<f64> {
        self.shape.and_then(|shape| shape.wall(cell, face))
    }

    fn is_air(&self, cell: usize) -> bool {
        self.level.kinds[cell] != SKIP
    }

    /// A body's resistance over the air's.
    fn ratio(&self, owner: u32) -> f64 {
        self.parts[owner as usize - 1].ratio
    }

    fn heat(
        &self,
        lift: [f32; 3],
        ambient: f32,
        stop: &dyn Fn() -> bool,
    ) -> Result<HeatLevel, FlowError> {
        let level = self.level;
        let count = level.places.count();
        let mut kinds = vec![DEAD; count];
        let mut solids = Vec::new();
        let mut others = Vec::new();
        let mut edges = Vec::new();
        let [nx, ny, nz] = level.places.cells;
        let margin = level.margin;
        for z in margin..nz - margin {
            if stop() {
                return Err(FlowError::Cancelled);
            }
            for y in margin..ny - margin {
                for x in margin..nx - margin {
                    let here = [x, y, z];
                    let cell = level.places.index(here);
                    let owner = self.owner(cell);
                    if owner == 0 && !self.is_air(cell) {
                        continue;
                    }
                    let own = self.record(here, cell, owner, &mut edges);
                    let plain = (1u32 << SEAM) - 1;
                    if owner > 0 {
                        solids.push(own);
                    } else if own.bits == plain {
                        kinds[cell] = AIR;
                    } else {
                        others.push(own);
                    }
                }
            }
        }
        let first = solids.len();
        let mut cells = solids;
        cells.extend(others);
        for (number, own) in cells.iter().enumerate() {
            kinds[own.cell as usize] = OWN + number as u32;
        }
        Ok(HeatLevel {
            kinds,
            cells,
            solids: first,
            seams: Vec::new(),
            edges,
            alpha: self.alpha as f32,
            lift,
            ambient,
        })
    }

    /// A cell's record; its places around the outermost box go to `edges`.
    fn record(&self, here: [usize; 3], cell: usize, owner: u32, edges: &mut Vec<Edge>) -> HeatCell {
        let level = self.level;
        let strides = strides(level);
        let alpha = self.alpha;
        let mut own = HeatCell {
            cell: cell as u32,
            ..HeatCell::default()
        };
        // The heat through faces that the capacity has to hold.
        let mut held = 0.0;
        for face in 0..6 {
            let (d, up) = (face / 2, face % 2 == 1);
            let there = cell.wrapping_add_signed(strides[face]);
            let bit = |from: u32| 1u32 << (from + face as u32);
            let last = level.places.cells[d] - level.margin - 1;
            let outside = self.outermost && here[d] == if up { last } else { level.margin };
            if outside {
                let side = self.sides[d][usize::from(up)];
                let mut edge = |beyond, from: usize| {
                    edges.push(Edge {
                        place: there as u32,
                        from: from as u32,
                        face: face as u32,
                        beyond,
                    });
                };
                let through = match side {
                    WarmSide::Insulated => 0.0,
                    WarmSide::Held(value) => {
                        edge(Beyond::Wall(value as f32), cell);
                        if owner > 0 {
                            own.bits |= bit(AIRY);
                            2.0 * alpha / self.ratio(owner)
                        } else {
                            held += 2.0 * alpha;
                            2.0 * alpha
                        }
                    }
                    WarmSide::Open | WarmSide::Periodic if owner > 0 => 0.0,
                    WarmSide::Open => {
                        edge(Beyond::Open, cell);
                        own.bits |= bit(FLOWS);
                        alpha
                    }
                    WarmSide::Periodic => {
                        let mut from = here;
                        from[d] = if up { level.margin } else { last };
                        edge(Beyond::Copy, level.places.index(from));
                        own.bits |= bit(FLOWS);
                        alpha
                    }
                };
                own.through[face] = through as f32;
                continue;
            }
            let other = self.owner(there);
            let through = if owner == 0 && other == 0 {
                if !self.is_air(there) {
                    let mut next = here;
                    next[d] = if up { here[d] + 1 } else { here[d] - 1 };
                    if self.covered.is_some_and(|(from, to)| {
                        (0..3).all(|d| next[d] >= from[d] && next[d] < to[d])
                    }) {
                        own.bits |= bit(SEAM);
                    }
                    0.0
                } else if let Some(q) = self.wall(cell, face) {
                    // A plate thinner than a cell.
                    let back = self.wall(there, face ^ 1).unwrap_or(1.0 - q);
                    let through = alpha / (q + back).max(2.0 * NEAREST);
                    held += through;
                    through
                } else {
                    own.bits |= bit(FLOWS);
                    let beyond = there.wrapping_add_signed(strides[face]);
                    // The outermost box has one layer around it.
                    let inside = !self.outermost
                        || if up {
                            here[d] + 1 < last
                        } else {
                            here[d] > level.margin + 1
                        };
                    if inside && self.is_air(beyond) && self.wall(there, face).is_none() {
                        own.bits |= bit(FAR);
                    }
                    alpha
                }
            } else if owner > 0 && other > 0 {
                if owner != other {
                    own.bits |= bit(TOUCH);
                }
                // Both surfaces crossed on the way: the air between them.
                let gap = match (self.wall(cell, face), self.wall(there, face ^ 1)) {
                    (Some(a), Some(b)) if 1.0 - a - b > GAP => 1.0 - a - b,
                    _ => 0.0,
                };
                alpha / (gap + 0.5 * (1.0 - gap) * (self.ratio(owner) + self.ratio(other)))
            } else {
                let (air, toward, body) = if owner == 0 {
                    (cell, face, other)
                } else {
                    own.bits |= bit(AIRY);
                    (there, face ^ 1, owner)
                };
                let q = self.wall(air, toward).unwrap_or(0.5).max(NEAREST);
                let through = alpha / (q + (1.0 - q) * self.ratio(body));
                if owner == 0 {
                    held += through;
                }
                through
            };
            own.through[face] = through as f32;
        }
        if owner > 0 {
            let part = &self.parts[owner as usize - 1];
            own.body = owner - 1;
            own.bits |= SOLID;
            if part.held.is_some() {
                own.bits |= HELD;
            }
            own.source = (part.source / self.counts[owner as usize - 1].max(1) as f64) as f32;
            let sum: f64 = own.through.iter().map(|v| f64::from(*v)).sum();
            own.capacity = if sum > 0.0 {
                (SLOWER * sum) as f32
            } else {
                1.0
            };
        } else {
            own.capacity = (1.0 + held) as f32;
        }
        own
    }
}

/// The sides of a finer box, each piece's register set in the outer cell's
/// record.
fn seams(outer: &Level, around: &mut HeatLevel, inner: &Level) -> Vec<Seam> {
    let own = inner.places.cells.map(|c| c - 2 * inner.margin);
    let from = [0, 1, 2].map(|d| inner.low[d] / 2 + outer.margin - outer.low[d]);
    let mut seams = Vec::new();
    for face in 0..6usize {
        let (d, up) = (face / 2, face % 2 == 1);
        let (a, b) = ((d + 1) % 3, (d + 2) % 3);
        for j in 0..own[b] / 2 {
            for i in 0..own[a] / 2 {
                let mut there = [0usize; 3];
                there[d] = if up {
                    from[d] + own[d] / 2
                } else {
                    from[d] - 1
                };
                (there[a], there[b]) = (from[a] + i, from[b] + j);
                let kind = around.kinds[outer.places.index(there)];
                let mut fine = [0usize; 3];
                fine[d] = if up { own[d] - 1 } else { 0 };
                (fine[a], fine[b]) = (2 * i, 2 * j);
                if kind < OWN {
                    continue;
                }
                around.cells[(kind - OWN) as usize].seam = seams.len() as u32;
                seams.push(Seam {
                    cell: inner.place(fine) as u32,
                    face: face as u32,
                });
            }
        }
    }
    seams
}

/// The temperature carried over a face from `from` to `to`, `far` lying behind
/// `from`; halfway between them where that cannot be read.
#[inline(always)]
fn limited(from: f32, to: f32, far: f32, readable: bool) -> f32 {
    let ahead = to - from;
    if !readable {
        return from + 0.5 * ahead;
    }
    let behind = from - far;
    if ahead * behind <= 0.0 {
        return from;
    }
    let (a, b) = (behind.abs(), ahead.abs());
    let step = (2.0 * a).min((b + 2.0 * a) / 3.0).min(2.0 * b);
    from + 0.5 * step.copysign(ahead)
}

/// The heat the air carries out of a cell over `face` in a step.
#[inline(always)]
fn carried(
    cell: usize,
    face: usize,
    readable: [bool; 2],
    strides: &[isize; 6],
    t: &[f32],
    air: &[Macro],
) -> f32 {
    let there = cell.wrapping_add_signed(strides[face]);
    let d = face / 2;
    let along = 0.5 * (air[cell][d] + air[there][d]);
    let out = if face % 2 == 1 { along } else { -along };
    let value = if out > 0.0 {
        let behind = cell.wrapping_add_signed(strides[face ^ 1]);
        limited(t[cell], t[there], t[behind], readable[0])
    } else {
        // The last layer of the outermost box has no place behind it.
        let beyond = if readable[1] {
            t[there.wrapping_add_signed(strides[face])]
        } else {
            0.0
        };
        limited(t[there], t[cell], beyond, readable[1])
    };
    out * value
}

/// Eight cells' temperatures from `at` on.
#[inline(always)]
fn warm_at<V: Eight>(t: &[f32], at: usize) -> Lanes<V> {
    Lanes::load(eight(&t[at..at + LANES]))
}

/// The speeds along axis `d` in eight cells from `at` on.
#[inline(always)]
fn speed_at<V: Eight>(air: &[Macro], at: usize, d: usize) -> Lanes<V> {
    let air = &air[at..at + LANES];
    let mut speeds = [0.0f32; LANES];
    for lane in 0..LANES {
        speeds[lane] = air[lane][d];
    }
    Lanes::load(&speeds)
}

/// [`limited`] of eight cells; `readable` is above 0 where the place behind can
/// be read, none where all can.
#[inline(always)]
fn limited_eight<V: Eight>(
    from: Lanes<V>,
    to: Lanes<V>,
    far: Lanes<V>,
    readable: Option<Lanes<V>>,
) -> Lanes<V> {
    let zero = Lanes::<V>::zero();
    let ahead = to - from;
    let behind = from - far;
    let (a, b) = (behind.size(), ahead.size());
    let twice: Lanes<V> = 2.0 * a;
    let step = twice
        .least((b + twice).over(Lanes::all(3.0)))
        .least(2.0 * b);
    let half: Lanes<V> = 0.5 * step;
    let moved = ahead.up_to(zero, from - half, from + half);
    let value = (ahead * behind).up_to(zero, from, moved);
    match readable {
        None => value,
        Some(readable) => readable.up_to(zero, from + 0.5 * ahead, value),
    }
}

/// The records of eight air cells side by side, for [`HeatLevel::next_eight`].
pub(crate) struct Records<V> {
    through: [Lanes<V>; 6],
    /// 1 where a record has the face's [`FLOWS`] and [`FAR`], else 0.
    flows: [Lanes<V>; 6],
    far: [Lanes<V>; 6],
    /// Every record's bits together.
    any: u32,
    capacity: Lanes<V>,
}

impl HeatLevel {
    /// The records of eight cells of these kinds; none when one has no record,
    /// or one of a body or beside a finer box.
    #[inline(always)]
    pub(crate) fn records<V: Eight>(&self, kinds: &[u32]) -> Option<Records<V>> {
        const OTHERS: u32 = (63 << SEAM) | SOLID | HELD;
        let kinds = &kinds[..LANES];
        let mut through = [[0.0f32; LANES]; 6];
        let mut flows = [[0.0f32; LANES]; 6];
        let mut far = [[0.0f32; LANES]; 6];
        let mut capacity = [0.0f32; LANES];
        let mut any = 0;
        for lane in 0..LANES {
            if kinds[lane] < OWN {
                return None;
            }
            let own = &self.cells[(kinds[lane] - OWN) as usize];
            if own.bits & OTHERS != 0 {
                return None;
            }
            any |= own.bits;
            capacity[lane] = own.capacity;
            for face in 0..6 {
                let has = |from: u32| ((own.bits >> (from + face as u32)) & 1) as f32;
                through[face][lane] = own.through[face];
                flows[face][lane] = has(FLOWS);
                far[face][lane] = has(FAR);
            }
        }
        let mut out = Records {
            through: [Lanes::zero(); 6],
            flows: [Lanes::zero(); 6],
            far: [Lanes::zero(); 6],
            any,
            capacity: Lanes::load(&capacity),
        };
        for face in 0..6 {
            out.through[face] = Lanes::load(&through[face]);
            out.flows[face] = Lanes::load(&flows[face]);
            out.far[face] = Lanes::load(&far[face]);
        }
        Some(out)
    }

    /// [`Self::next`] of eight cells from `cell` on (mitcad#7178): air among air,
    /// or air of these records. The sums are taken in the same order, so the
    /// temperatures are the same.
    #[inline(always)]
    pub(crate) fn next_eight<V: Eight>(
        &self,
        cell: usize,
        strides: &[isize; 6],
        t: &[f32],
        air: &[Macro],
        records: Option<&Records<V>>,
    ) -> Lanes<V> {
        let zero = Lanes::<V>::zero();
        let here = warm_at::<V>(t, cell);
        let mut gained = zero;
        for face in 0..6 {
            let d = face / 2;
            let there = cell.wrapping_add_signed(strides[face]);
            let next = warm_at::<V>(t, there);
            let along: Lanes<V> =
                0.5 * (speed_at::<V>(air, cell, d) + speed_at::<V>(air, there, d));
            let out = if face % 2 == 1 { along } else { -along };
            // Against the way out: the place behind the cell where the air
            // leaves it, behind the neighbour where it comes in.
            let behind = warm_at::<V>(t, cell.wrapping_add_signed(strides[face ^ 1]));
            // The last layer of the outermost box has no place behind it.
            let beyond = if records.is_none_or(|own| (own.any >> (FAR + face as u32)) & 1 == 1) {
                warm_at::<V>(t, there.wrapping_add_signed(strides[face]))
            } else {
                zero
            };
            let from = out.up_to(zero, next, here);
            let to = out.up_to(zero, here, next);
            let far = out.up_to(zero, beyond, behind);
            match records {
                None => {
                    let carried = out * limited_eight(from, to, far, None);
                    gained = gained + (self.alpha * (next - here) - carried);
                }
                Some(own) => {
                    let readable = out.up_to(zero, own.far[face], own.flows[face ^ 1]);
                    let carried = out * limited_eight(from, to, far, Some(readable));
                    gained = gained + own.through[face] * (next - here);
                    gained = gained - own.flows[face].up_to(zero, zero, carried);
                }
            }
        }
        match records {
            None => here + gained,
            Some(own) => here + gained.over(own.capacity),
        }
    }

    /// The heat that leaves the four fine cells of a piece of this box's side in a
    /// step, in the outer cells' (one holds eight fine ones).
    pub(crate) fn seam(&self, seam: &Seam, strides: &[isize; 6], t: &[f32], air: &[Macro]) -> f32 {
        let face = seam.face as usize;
        let d = face / 2;
        let (a, b) = (
            strides[2 * ((d + 1) % 3) + 1],
            strides[2 * ((d + 2) % 3) + 1],
        );
        let mut sum = 0.0;
        for step in [0, a, b, a + b] {
            let cell = (seam.cell as usize).wrapping_add_signed(step);
            let there = cell.wrapping_add_signed(strides[face]);
            sum += self.alpha * (t[cell] - t[there])
                + carried(cell, face, [true, true], strides, t, air);
        }
        0.125 * sum
    }

    /// A cell's temperature after a step; `seams`: the heat out of the finer
    /// box since the last.
    #[inline]
    pub(crate) fn next(
        &self,
        cell: usize,
        strides: &[isize; 6],
        t: &[f32],
        air: &[Macro],
        seams: &[f32],
    ) -> f32 {
        let here = t[cell];
        let kind = self.kinds[cell];
        if kind == AIR {
            let mut gained = 0.0;
            for face in 0..6 {
                let there = cell.wrapping_add_signed(strides[face]);
                gained += self.alpha * (t[there] - here)
                    - carried(cell, face, [true, true], strides, t, air);
            }
            return here + gained;
        }
        let Some(own) = kind.checked_sub(OWN).map(|k| &self.cells[k as usize]) else {
            return here;
        };
        if own.bits & HELD != 0 {
            return here;
        }
        let has = |from: u32, face: usize| own.bits >> (from + face as u32) & 1 == 1;
        let mut gained = own.source;
        for face in 0..6 {
            if has(SEAM, face) {
                gained += seams[own.seam as usize];
                continue;
            }
            let there = cell.wrapping_add_signed(strides[face]);
            gained += own.through[face] * (t[there] - here);
            if has(FLOWS, face) {
                let readable = [has(FLOWS, face ^ 1), has(FAR, face)];
                gained -= carried(cell, face, readable, strides, t, air);
            }
        }
        let [radiated, slope] = radiated(own.loss, here, self.ambient);
        here + (gained - radiated) / (own.capacity + slope)
    }

    /// What each of the bodies' cells gives in a step: to the air, to the
    /// surroundings, to another body; and its temperature.
    pub(crate) fn exchanged(&self, strides: &[isize; 6], t: &[f32]) -> Vec<[f32; 4]> {
        self.cells[..self.solids]
            .iter()
            .map(|own| {
                let cell = own.cell as usize;
                let here = t[cell];
                let (mut air, mut touch) = (0.0, 0.0);
                for face in 0..6 {
                    let there = cell.wrapping_add_signed(strides[face]);
                    let given = own.through[face] * (here - t[there]);
                    if own.bits >> (AIRY + face as u32) & 1 == 1 {
                        air += given;
                    } else if own.bits >> (TOUCH + face as u32) & 1 == 1 {
                        touch += given;
                    }
                }
                [air, radiated(own.loss, here, self.ambient)[0], touch, here]
            })
            .collect()
    }
}

/// What a cell radiates in a step at a temperature over the surroundings', and
/// what a kelvin more would add. Written without the difference of the
/// fourth powers, which single precision loses.
#[inline(always)]
pub(crate) fn radiated(loss: f32, warm: f32, ambient: f32) -> [f32; 2] {
    let kelvin = warm + ambient;
    [
        loss * warm * (kelvin + ambient) * (kelvin * kelvin + ambient * ambient),
        4.0 * loss * kelvin * kelvin * kelvin,
    ]
}

/// Whether a place of a box is one of its own air cells, not a ghost.
pub(crate) fn stepped(level: &Level, cell: usize) -> bool {
    let kind = level.kinds[cell];
    match kind.checked_sub(WALL) {
        Some(wall) => !level.walls[wall as usize].ghost,
        None => kind == crate::tank::FLUID,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_carried_temperature_stays_between_its_neighbours() {
        // A smooth slope is carried by its value on the face.
        assert!((limited(1.0, 2.0, 0.0, true) - 1.5).abs() < 1e-7);
        // At a top or a jump no higher than the cell the air comes from.
        assert_eq!(limited(2.0, 1.0, 1.0, true), 2.0);
        for (from, to, far) in [(0.0, 1.0, -0.01), (1.0, 0.0, 1.2), (0.3, 0.4, 0.0)] {
            let value = limited(from, to, far, true);
            assert!(value >= from.min(to) && value <= from.max(to), "{value}");
        }
        assert_eq!(limited(0.0, 1.0, 9.0, false), 0.5);
    }

    #[test]
    fn radiation_follows_the_fourth_power() {
        let (loss, ambient) = (2e-9f32, 293.15f32);
        let [heat, slope] = radiated(loss, 60.0, ambient);
        let exact = 2e-9 * (353.15f64.powi(4) - 293.15f64.powi(4));
        assert!((f64::from(heat) - exact).abs() < 1e-5 * exact);
        assert!((f64::from(slope) - 8e-9 * 353.15f64.powi(3)).abs() < 1e-5);
        assert_eq!(radiated(loss, 0.0, ambient)[0], 0.0);
    }
}
