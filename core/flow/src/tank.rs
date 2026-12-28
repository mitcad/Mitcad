// SPDX-License-Identifier: MIT
//! The boxes of cells a flow is solved in, laid out before the solve: what
//! each cell is, the walls it meets, how a box hands its flow to the finer
//! box inside it and back, and what enters at the outer sides. The backends
//! ([`crate::cpu`], [`crate::gpu`]) hold the populations and step them.
//!
//! - **Boxes:** the outermost box holds the next, whose cells are half as
//!   large and step twice as often, and so on ([`Layout::boxes`]). A box has
//!   two layers of ghost cells around it and one more that is never stepped.
//! - **Seams** (Rohde, Kandhai, Derksen and van den Akker, Int. J. Numer.
//!   Meth. Fluids 51 (2006) 439-468, in the order of Schornbaum and Rüde,
//!   SIAM J. Sci. Comput. 38 (2016) C96-C126): after a step of the outer box
//!   its leaving populations are handed to the ghost cells ("explosion"),
//!   the inner box takes two steps in which the ghost cells only pass their
//!   populations on, and what reached the ghost cells from inside is
//!   averaged over the eight cells of each outer cell ("coalescence").
//!   Every population crosses a seam once, so its faces keep the mass and
//!   the momentum exactly; only a path that cuts across an edge of the box
//!   is seen by both boxes, a difference of about 1e-8 of the mass, and an
//!   even shear is off by up to 0.3 % of its speed in the outer cells at
//!   such an edge. The explosion follows the outer cells' slopes, which the mean over the
//!   eight does not see.
//! - **Walls** between two cells at a share `q` of the way (the 2015 paper's
//!   appendix E): what comes back is `((1 - q) f + q f* + q f*⁻) / (1 + q)`,
//!   with `f` the population before and after the collision and `f*⁻` the
//!   opposite one after it, (E.1) to (E.3). The solver has both at hand when
//!   it collides the cell, so the paper's estimate (E.4) of the first from
//!   the second, which fails at a relaxation rate of 1, is not needed.

use std::collections::HashMap;
use std::sync::Arc;

use mitcad_vec3::Vec3;
use mitcad_voxel::VoxelGrid;

use crate::collide::Rates;
use crate::error::FlowError;
use crate::lattice::{Places, Q, direction, equilibrium, opposite, weight};

/// A cell that is stepped.
pub const FLUID: u32 = 0;
/// A cell inside a body, outside the tunnel or under a finer box.
pub const SKIP: u32 = 1;
/// A ghost cell: passes its populations on.
pub const GHOST: u32 = 2;
/// Cells from here on meet a wall: the number less this is its place in
/// [`Level::walls`].
pub const WALL: u32 = 3;

/// A velocity by position.
pub type Profile = Arc<dyn Fn(Vec3) -> [f64; 3] + Send + Sync>;

/// A side of the outermost box (velocities in cells per step).
#[derive(Clone)]
pub enum Side {
    /// A wall that moves along itself, or an inlet of a given velocity.
    Wall(Profile),
    /// Undisturbed air of density 1: the arriving populations are its
    /// equilibrium, so waves mostly leave.
    Far([f64; 3]),
    /// An outlet that lets pressure waves out: the arriving populations are
    /// those of a cell's sound travel upstream (appendix F, (F.2), with the
    /// populations after the collision).
    Outlet,
    /// An outlet held at density 1 (the opposite population's even part
    /// reversed about the equilibrium of that density).
    Pressure,
    /// The opposite side's flow comes in.
    Periodic,
}

impl Side {
    /// A wall at rest.
    pub fn still() -> Self {
        Self::Wall(Arc::new(|_| [0.0; 3]))
    }
}

/// What the bodies are in a grid: the cells inside them and the links they
/// cut, by cell: the share of the way to the neighbour at which the body
/// begins, by direction, below 0 where it does not.
#[derive(Clone, Debug, Default)]
pub struct Cuts {
    pub solid: Vec<bool>,
    pub links: HashMap<usize, [f32; Q]>,
}

/// A link that is not cut.
pub const OPEN: f32 = -1.0;

/// The first state of a flow by position: the density less 1 and the
/// velocity in cells per step.
pub type State = Arc<dyn Fn(Vec3) -> (f64, [f64; 3]) + Send + Sync>;

/// The first state of a flow.
#[derive(Clone)]
pub enum Start {
    /// This velocity everywhere, density 1.
    Uniform([f64; 3]),
    By(State),
    /// `wind` everywhere but `stirred` between two corners, density 1.
    Stirred {
        wind: [f64; 3],
        stirred: [f64; 3],
        low: Vec3,
        high: Vec3,
    },
}

/// How the boxes lie, in what is around them.
pub struct Layout<'a> {
    /// The outermost box's lowest corner and cell size.
    pub origin: Vec3,
    pub size: f64,
    /// Its cells.
    pub cells: [usize; 3],
    /// Each finer box in the cells of the box around it, `low..high`.
    pub boxes: Vec<([usize; 3], [usize; 3])>,
    /// The outer sides, low and high along each axis.
    pub sides: [[Side; 2]; 3],
    /// The viscosity in the finest cells squared per step.
    pub viscosity: f64,
    /// The bodies in a grid.
    pub bodies: &'a dyn Fn(&VoxelGrid) -> Cuts,
    pub start: Start,
    /// The point torques are taken about.
    pub centre: Vec3,
}

/// A cell that meets walls.
#[derive(Clone, Debug)]
pub struct WallCell {
    pub cell: u32,
    /// The wall's share of the way along each direction, below 0: none.
    pub q: [f32; Q],
    /// What a moving wall adds to each arriving population.
    pub add: [f32; Q],
    /// The directions whose wall is a body (a bit each): they carry its
    /// force.
    pub body: u32,
    pub ghost: bool,
}

/// A ghost cell's outer cell: `half` has a bit per axis for the upper half
/// it lies in, `lower` and `upper` one per axis for the outer cell's
/// neighbours its slope can use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Explode {
    pub ghost: u32,
    pub outer: u32,
    pub half: u8,
    pub lower: u8,
    pub upper: u8,
}

/// An outer cell beside the finer box: `mask` has a bit per direction that
/// arrives from under it, `ghosts` is the lowest of its eight ghost cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coalesce {
    pub outer: u32,
    pub ghosts: u32,
    pub mask: u32,
}

/// What a population arriving from outside the outermost box is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entering {
    /// This value.
    Far(f32),
    /// By (F.2) from the cell itself and the one upstream.
    Outlet(u32),
    /// From the opposite population at density 1.
    Pressure,
    /// What leaves this cell.
    Copy(u32),
}

/// A population arriving from outside: at `cell` along `along`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bound {
    pub cell: u32,
    pub along: u32,
    pub from: Entering,
}

/// A box of cells.
pub struct Level {
    /// Its cells with the layers around them.
    pub places: Places,
    /// The layers around it.
    pub margin: usize,
    /// Its first cell counted in its own cells from the tunnel's corner.
    pub low: [usize; 3],
    pub size: f64,
    pub rates: Rates,
    pub kinds: Vec<u32>,
    /// In the order of their cells.
    pub walls: Vec<WallCell>,
    /// From and to the box around it: the ghosts of an outer cell follow each
    /// other.
    pub explode: Vec<Explode>,
    pub coalesce: Vec<Coalesce>,
    /// The torques' centre in its cells from its lowest place's middle.
    pub centre: [f64; 3],
    /// A force in its cells and steps, times this, is in the finest ones.
    pub force_scale: f64,
}

impl Level {
    /// Its own cells, without the layers around them, as a grid.
    pub fn grid(&self, origin: Vec3) -> VoxelGrid {
        VoxelGrid {
            origin: [0, 1, 2].map(|d| origin[d] + self.low[d] as f64 * self.size),
            size: self.size,
            cells: self.places.cells.map(|c| c - 2 * self.margin),
        }
    }

    /// The place of one of its own cells.
    pub fn place(&self, cell: [usize; 3]) -> usize {
        self.places.index(cell.map(|c| c + self.margin))
    }
}

/// The boxes, the outermost first.
pub struct Tank {
    pub origin: Vec3,
    pub levels: Vec<Level>,
    pub bounds: Vec<Bound>,
    start: Start,
}

/// The layers around the outermost box and around the others.
const OUTER_MARGIN: usize = 1;
const INNER_MARGIN: usize = 3;

impl Tank {
    /// Lays the boxes out. Refused in words when a finer box does not lie
    /// two cells inside the one around it (or on a wall of the tunnel).
    pub fn new(layout: &Layout<'_>) -> Result<Self, FlowError> {
        Self::new_until(layout, &|| false)
    }

    /// [`Tank::new`] that ends with [`FlowError::Cancelled`] soon after
    /// `stop` says so (mitcad#6426): it looks after each box's bodies and at
    /// each plane of its cells, and while it joins the boxes. `layout.bodies`
    /// looks at it too where it takes long ([`crate::cuts::cuts_until`]).
    pub fn new_until(layout: &Layout<'_>, stop: &dyn Fn() -> bool) -> Result<Self, FlowError> {
        let count = layout.boxes.len() + 1;
        // Each box's first cell and cells, in its own cells from the
        // tunnel's corner.
        let mut lows = vec![[0usize; 3]];
        let mut cells = vec![layout.cells];
        for (inner, (low, high)) in layout.boxes.iter().enumerate() {
            for d in 0..3 {
                let whole = cells[inner][d];
                let wall = |side: usize| matches!(layout.sides[d][side], Side::Wall(_));
                let from_low = low[d] >= 2 || (low[d] == 0 && lows[inner][d] == 0 && wall(0));
                let end = lows[inner][d] + whole == layout.cells[d] << inner;
                let from_high = high[d] + 2 <= whole || (high[d] == whole && end && wall(1));
                if high[d] <= low[d] || !from_low || !from_high {
                    return Err(FlowError::Setup(
                        "a box of finer cells does not lie inside the box around it".to_owned(),
                    ));
                }
            }
            lows.push([0, 1, 2].map(|d| 2 * (lows[inner][d] + low[d])));
            cells.push([0, 1, 2].map(|d| 2 * (high[d] - low[d])));
        }
        let mut levels = Vec::with_capacity(count);
        for index in 0..count {
            let covered = layout.boxes.get(index).copied();
            levels.push(level(
                layout,
                index,
                count,
                lows[index],
                cells[index],
                covered,
                stop,
            )?);
        }
        if stop() {
            return Err(FlowError::Cancelled);
        }
        for inner in 1..count {
            let (outer, rest) = levels.split_at_mut(inner);
            join(&outer[inner - 1], &mut rest[0], stop)?;
        }
        let bounds = bounds(layout, &levels[0], stop)?;
        Ok(Self {
            origin: layout.origin,
            levels,
            bounds,
            start: layout.start.clone(),
        })
    }

    /// The first populations of a box: after an even number of steps the
    /// place `s` of direction `i` holds what left `s` (`i >= 13`) or
    /// `s - c_i`.
    pub fn first(&self, level: usize) -> Vec<f32> {
        match self.first_until(level, &|| false) {
            Some(first) => first,
            None => unreachable!("only a stop ends it early"),
        }
    }

    /// [`Tank::first`] that asks `stopped` before each direction
    /// (mitcad#6426: a large box takes gigabytes); none once it says so.
    pub fn first_until(&self, level: usize, stopped: &dyn Fn() -> bool) -> Option<Vec<f32>> {
        let level = &self.levels[level];
        let count = level.places.count();
        let mut first = vec![0.0f32; Q * count];
        for (i, places) in first.chunks_mut(count).enumerate() {
            if stopped() {
                return None;
            }
            let by = match &self.start {
                Start::Uniform(u) => {
                    places.fill(equilibrium(i, 0.0, *u) as f32);
                    continue;
                }
                Start::Stirred {
                    wind,
                    stirred,
                    low,
                    high,
                } => {
                    places.fill(equilibrium(i, 0.0, *wind) as f32);
                    let value = equilibrium(i, 0.0, *stirred) as f32;
                    // The places whose cells' middles lie between the corners.
                    let [xs, ys, zs] = [0, 1, 2].map(|d| {
                        let back = if i < 13 {
                            i64::from(direction(i)[d])
                        } else {
                            0
                        };
                        let first = (level.low[d] as i64 - level.margin as i64 - back) as f64;
                        let place = |at: f64| (at - self.origin[d]) / level.size - 0.5 - first;
                        let most = level.places.cells[d] as f64;
                        let from = place(low[d]).ceil().clamp(0.0, most) as usize;
                        let to = (place(high[d]).floor() + 1.0).clamp(0.0, most) as usize;
                        from..to.max(from)
                    });
                    for z in zs {
                        for y in ys.clone() {
                            let row = level.places.index([0, y, z]);
                            places[row + xs.start..row + xs.end].fill(value);
                        }
                    }
                    continue;
                }
                Start::By(by) => by,
            };
            let c = direction(i);
            for (s, value) in places.iter_mut().enumerate() {
                let place = level.places.coords(s);
                let centre = [0, 1, 2].map(|d| {
                    let back = if i < 13 { i64::from(c[d]) } else { 0 };
                    let cell = (level.low[d] + place[d]) as i64 - level.margin as i64 - back;
                    self.origin[d] + (cell as f64 + 0.5) * level.size
                });
                let (drho, u) = by(centre);
                *value = equilibrium(i, drho, u) as f32;
            }
        }
        Some(first)
    }

    /// The number of cells stored.
    pub fn cells(&self) -> usize {
        self.levels.iter().map(|l| l.places.count()).sum()
    }

    /// The cell updates of one step of the outermost box.
    pub fn updates(&self) -> f64 {
        self.levels
            .iter()
            .enumerate()
            .map(|(k, l)| {
                let stepped = l.kinds.iter().filter(|kind| **kind != SKIP).count();
                stepped as f64 * (1u64 << k) as f64
            })
            .sum()
    }

    /// The steps of the finest box in one of the outermost.
    pub fn substeps(&self) -> usize {
        1 << (self.levels.len() - 1)
    }
}

/// A box without what joins it to the others.
fn level(
    layout: &Layout<'_>,
    index: usize,
    count: usize,
    low: [usize; 3],
    own: [usize; 3],
    covered: Option<([usize; 3], [usize; 3])>,
    stop: &dyn Fn() -> bool,
) -> Result<Level, FlowError> {
    let margin = if index == 0 {
        OUTER_MARGIN
    } else {
        INNER_MARGIN
    };
    let places = Places::new(own.map(|c| c + 2 * margin));
    if u32::try_from(places.count())
        .ok()
        .is_none_or(|n| n > u32::MAX - WALL)
    {
        return Err(FlowError::TooLarge);
    }
    let size = layout.size / (1u64 << index) as f64;
    // The tunnel in these cells.
    let whole = layout.cells.map(|c| (c << index) as i64);
    let global = |place: [usize; 3]| -> [i64; 3] {
        [0, 1, 2].map(|d| (low[d] + place[d]) as i64 - margin as i64)
    };
    let centre_of =
        |g: [i64; 3]| -> Vec3 { [0, 1, 2].map(|d| layout.origin[d] + (g[d] as f64 + 0.5) * size) };
    let corner = global([0; 3]);
    let cuts = (layout.bodies)(&VoxelGrid {
        origin: [0, 1, 2].map(|d| layout.origin[d] + corner[d] as f64 * size),
        size,
        cells: places.cells,
    });
    if stop() {
        return Err(FlowError::Cancelled);
    }
    let finest = 1u64 << (count - 1 - index);
    let mut kinds = vec![SKIP; places.count()];
    let mut walls = Vec::new();
    let [nx, ny, nz] = places.cells;
    for z in 1..nz - 1 {
        if stop() {
            return Err(FlowError::Cancelled);
        }
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = [x, y, z];
                let cell = places.index(here);
                let g = global(here);
                let outside = (0..3).any(|d| g[d] < 0 || g[d] >= whole[d]);
                let under = covered.is_some_and(|(from, to)| {
                    (0..3).all(|d| here[d] >= from[d] + margin && here[d] < to[d] + margin)
                });
                if outside || under || cuts.solid.get(cell).copied().unwrap_or(false) {
                    continue;
                }
                let ghost = index > 0
                    && (0..3).any(|d| here[d] < margin || here[d] >= places.cells[d] - margin);
                kinds[cell] = if ghost { GHOST } else { FLUID };
                let mut wall = WallCell {
                    cell: cell as u32,
                    q: [OPEN; Q],
                    add: [0.0; Q],
                    body: 0,
                    ghost,
                };
                let mut meets = false;
                for i in (0..Q).filter(|i| *i != 13) {
                    let c = direction(i);
                    let side = (0..3).find_map(|d| {
                        let to = g[d] + i64::from(c[d]);
                        let side = if to < 0 {
                            &layout.sides[d][0]
                        } else if to >= whole[d] {
                            &layout.sides[d][1]
                        } else {
                            return None;
                        };
                        match side {
                            Side::Wall(velocity) => Some(velocity),
                            _ => None,
                        }
                    });
                    if let Some(velocity) = side {
                        let q = 0.5;
                        let at = centre_of(g);
                        let at = [0, 1, 2].map(|d| at[d] + q * f64::from(c[d]) * size);
                        let u = velocity(at);
                        let along: f64 = (0..3).map(|d| f64::from(c[d]) * u[d]).sum();
                        wall.q[i] = q as f32;
                        // (E.2) divided as (E.1) divides it.
                        wall.add[opposite(i)] = (-6.0 * weight(i) * along / (1.0 + q)) as f32;
                        meets = true;
                    }
                }
                if let Some(links) = cuts.links.get(&cell) {
                    for (i, q) in links.iter().enumerate() {
                        if *q >= 0.0 && i != 13 && (wall.q[i] < 0.0 || *q < wall.q[i]) {
                            wall.q[i] = q.min(1.0);
                            wall.add[opposite(i)] = 0.0;
                            wall.body |= 1 << i;
                            meets = true;
                        }
                    }
                }
                if meets {
                    kinds[cell] = WALL + walls.len() as u32;
                    walls.push(wall);
                }
            }
        }
    }
    Ok(Level {
        places,
        margin,
        low,
        size,
        rates: Rates::of_viscosity(layout.viscosity / finest as f64),
        kinds,
        walls,
        explode: Vec::new(),
        coalesce: Vec::new(),
        centre: [0, 1, 2]
            .map(|d| (layout.centre[d] - layout.origin[d]) / size - corner[d] as f64 - 0.5),
        force_scale: (finest * finest) as f64,
    })
}

/// Joins a box to the one around it; [`FlowError::Cancelled`] once `stop` says
/// so, asked at each plane of cells.
fn join(outer: &Level, inner: &mut Level, stop: &dyn Fn() -> bool) -> Result<(), FlowError> {
    // A cell of the inner box's places, in the outer's.
    let outer_place = |here: [usize; 3]| -> ([usize; 3], u8) {
        let mut half = 0;
        let place = [0, 1, 2].map(|d| {
            // Every box begins on an even cell; the ghosts may begin below
            // the tunnel, so the layers around are added first.
            let shifted = inner.low[d] + here[d] + 1;
            debug_assert_eq!(inner.margin, 3);
            half |= u8::from(shifted % 2 == 1) << d;
            shifted / 2 + outer.margin - outer.low[d] - 2
        });
        (place, half)
    };
    let usable = |place: [usize; 3], d: usize, up: bool| -> bool {
        let mut at = place;
        at[d] = if up { at[d] + 1 } else { at[d] - 1 };
        outer.kinds[outer.places.index(at)] != SKIP
    };
    let mut explode = Vec::new();
    let [nx, ny, nz] = inner.places.cells;
    let ghost = |here: [usize; 3]| {
        (0..3).any(|d| here[d] < inner.margin || here[d] >= inner.places.cells[d] - inner.margin)
    };
    for z in 1..nz - 1 {
        if stop() {
            return Err(FlowError::Cancelled);
        }
        for y in 1..ny - 1 {
            for x in 1..nx - 1 {
                let here = [x, y, z];
                let cell = inner.places.index(here);
                if !ghost(here) || inner.kinds[cell] == SKIP {
                    continue;
                }
                let (place, half) = outer_place(here);
                let bits = |up: bool| {
                    (0..3).fold(0u8, |bits, d| bits | (u8::from(usable(place, d, up)) << d))
                };
                explode.push(Explode {
                    ghost: cell as u32,
                    outer: outer.places.index(place) as u32,
                    half,
                    lower: bits(false),
                    upper: bits(true),
                });
            }
        }
    }
    // The up to eight ghosts of an outer cell one after the other, so that a
    // backend reads what left it once (mitcad#7178); they are independent.
    explode.sort_by_key(|entry| entry.outer);
    // The outer cells the inner box covers, and those beside it.
    let from = [0, 1, 2].map(|d| inner.low[d] / 2 + outer.margin - outer.low[d]);
    let to = [0, 1, 2].map(|d| from[d] + (inner.places.cells[d] - 2 * inner.margin) / 2);
    let covers =
        |place: [i64; 3]| (0..3).all(|d| place[d] >= from[d] as i64 && place[d] < to[d] as i64);
    let mut coalesce = Vec::new();
    for z in from[2] - 1..=to[2] {
        if stop() {
            return Err(FlowError::Cancelled);
        }
        for y in from[1] - 1..=to[1] {
            for x in from[0] - 1..=to[0] {
                let here = [x, y, z];
                let cell = outer.places.index(here);
                let signed = here.map(|v| v as i64);
                if covers(signed) || outer.kinds[cell] == SKIP {
                    continue;
                }
                let wall = outer.kinds[cell]
                    .checked_sub(WALL)
                    .map(|k| &outer.walls[k as usize]);
                let mut mask = 0u32;
                for i in (0..Q).filter(|i| *i != 13) {
                    let c = direction(i);
                    let source = [0, 1, 2].map(|d| signed[d] - i64::from(c[d]));
                    if covers(source) && wall.is_none_or(|w| w.q[opposite(i)] < 0.0) {
                        mask |= 1 << i;
                    }
                }
                if mask == 0 {
                    continue;
                }
                // The lowest of its eight cells in the inner box's places.
                let ghosts = [0, 1, 2].map(|d| (2 * here[d] + inner.margin) - 2 * from[d]);
                coalesce.push(Coalesce {
                    outer: cell as u32,
                    ghosts: inner.places.index(ghosts) as u32,
                    mask,
                });
            }
        }
    }
    inner.explode = explode;
    inner.coalesce = coalesce;
    Ok(())
}

/// What arrives from outside the outermost box; [`FlowError::Cancelled`] once
/// `stop` says so, asked at each plane of cells.
fn bounds(
    layout: &Layout<'_>,
    outer: &Level,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<Bound>, FlowError> {
    let mut bounds = Vec::new();
    let places = &outer.places;
    let own = layout.cells;
    let plane = places.cells[0] * places.cells[1];
    for (cell, kind) in outer.kinds.iter().enumerate() {
        if cell.is_multiple_of(plane) && stop() {
            return Err(FlowError::Cancelled);
        }
        if *kind == SKIP {
            continue;
        }
        let here = places.coords(cell);
        if (0..3).all(|d| here[d] > 1 && here[d] < own[d]) {
            continue;
        }
        let wall = kind.checked_sub(WALL).map(|k| &outer.walls[k as usize]);
        for i in (0..Q).filter(|i| *i != 13) {
            if wall.is_some_and(|w| w.q[opposite(i)] >= 0.0) {
                continue;
            }
            let c = direction(i);
            let source = [0, 1, 2].map(|d| here[d] as i64 - i64::from(c[d]));
            let crossed: Vec<(usize, &Side)> = (0..3)
                .filter_map(|d| {
                    if source[d] < 1 {
                        Some((d, &layout.sides[d][0]))
                    } else if source[d] > own[d] as i64 {
                        Some((d, &layout.sides[d][1]))
                    } else {
                        None
                    }
                })
                .collect();
            if crossed.is_empty() {
                continue;
            }
            let far = crossed.iter().find_map(|(_, side)| match side {
                Side::Far(u) => Some(*u),
                _ => None,
            });
            let outlet = crossed.iter().find(|(_, s)| matches!(s, Side::Outlet));
            let from = if let Some(u) = far {
                Entering::Far(equilibrium(i, 0.0, u) as f32)
            } else if let Some((d, _)) = outlet {
                // One cell back from the side.
                let mut up = here;
                up[*d] = if source[*d] < 1 {
                    here[*d] + 1
                } else {
                    here[*d] - 1
                };
                Entering::Outlet(places.index(up) as u32)
            } else if crossed.iter().any(|(_, s)| matches!(s, Side::Pressure)) {
                Entering::Pressure
            } else {
                let wrapped = [0, 1, 2].map(|d| {
                    let n = own[d] as i64;
                    ((source[d] - 1).rem_euclid(n) + 1) as usize
                });
                Entering::Copy(places.index(wrapped) as u32)
            };
            bounds.push(Bound {
                cell: cell as u32,
                along: i as u32,
                from,
            });
        }
    }
    Ok(bounds)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stop ends the joining of two boxes and the outer sides' list at their
    /// first look (mitcad#7126).
    #[test]
    fn joining_the_boxes_stops() {
        let layout = Layout {
            origin: [0.0; 3],
            size: 1.0,
            cells: [12; 3],
            boxes: vec![([3; 3], [9; 3])],
            sides: [
                [Side::Far([0.0; 3]), Side::Outlet],
                [Side::Far([0.0; 3]), Side::Far([0.0; 3])],
                [Side::Far([0.0; 3]), Side::Far([0.0; 3])],
            ],
            viscosity: 0.1,
            bodies: &crate::cooling::nothing,
            start: Start::Uniform([0.0; 3]),
            centre: [0.0; 3],
        };
        let mut tank = Tank::new(&layout).expect("a tank");
        assert!(!tank.levels[1].explode.is_empty() && !tank.levels[1].coalesce.is_empty());
        assert!(!tank.bounds.is_empty());
        let (outer, inner) = tank.levels.split_at_mut(1);
        let joined = join(&outer[0], &mut inner[0], &|| true);
        assert_eq!(joined, Err(FlowError::Cancelled));
        let listed = bounds(&layout, &outer[0], &|| true).map(|_| ());
        assert_eq!(listed, Err(FlowError::Cancelled));
    }
}
