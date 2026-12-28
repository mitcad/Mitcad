// SPDX-License-Identifier: MIT
//! What is asked: bodies in a steady wind, and the tunnel the solver lays
//! around them. No meshing: the bodies' triangles are cut into cells.
//!
//! The tunnel's X runs with the wind, its Z is as near the design's Z as
//! that allows (the design's X for a wind along Z), its Y completes them.
//!
//! **Size.** The Reynolds number and the detail count along the body's
//! middle dimension: a sphere's diameter, a wing's chord, a rod's width, a
//! car's width. The drag coefficient is on the area the wind sees.
//!
//! **The boxes** (each around the one before, in sizes of the body): 0.2
//! ahead, beside and above and 0.4 behind; 0.6 and 2.4; 1.75 and 5.5; 5 and
//! 12, where undisturbed air comes in on five sides and leaves on the
//! sixth.

use mitcad_airfoil::Air;
use mitcad_vec3::{self as v3, Vec3};

use crate::cuts::{cuts_until, extent};
use crate::error::FlowError;
use crate::tank::{Layout, Side, Start, Tank};
use crate::thin;

/// The wind's speed in cells per step: the solver's Mach number is 0.087.
pub const SPEED: f64 = 0.05;
/// The viscosity in cells squared per step above which the steps are made
/// shorter instead (a slow, sticky flow).
const MOST_VISCOSITY: f64 = 0.25;
/// The highest Mach number taken: air is held at one density.
pub const MOST_MACH: f64 = 0.3;
/// The lowest Reynolds number taken.
pub const LEAST_REYNOLDS: f64 = 1.0;
/// The fewest and most cells across the body.
pub const CELLS_ACROSS: (f64, f64) = (8.0, 400.0);
/// The Reynolds numbers of the published cases every check holds the solver to
/// (the crate's README): results outside are not checked. The range grows when
/// the benchmarks above it have run.
pub const CHECKED: (f64, f64) = (20.0, 100.0);

/// How fine the cells are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Detail {
    /// 40 cells across the body.
    Quick,
    /// 64.
    #[default]
    Normal,
    /// 100.
    Fine,
    /// Cells of this size (mm) at the body.
    Cell(f64),
}

impl Detail {
    /// The cells across a body of `length` (mm).
    pub fn across(self, length: f64) -> f64 {
        match self {
            Self::Quick => 40.0,
            Self::Normal => 64.0,
            Self::Fine => 100.0,
            Self::Cell(size) => length / size,
        }
    }
}

/// Bodies in a wind.
#[derive(Clone, Debug)]
pub struct Problem {
    /// Each body's closed surface in the design (mm), triangles
    /// counter-clockwise seen from outside.
    pub bodies: Vec<Vec<[Vec3; 3]>>,
    /// Where the wind blows to.
    pub direction: Vec3,
    /// m/s.
    pub speed: f64,
    /// Air or another fluid of constant density.
    pub fluid: Air,
    /// The gap under the bodies to a ground that moves with the wind (mm).
    pub ground: Option<f64>,
    pub detail: Detail,
}

/// The tunnel's axes and middle in the design.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: Vec3,
    /// Along the wind, to its side, up.
    pub axes: [Vec3; 3],
}

impl Frame {
    /// A point of the design in the tunnel.
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.vector(v3::sub(p, self.origin))
    }

    /// A vector of the design in the tunnel.
    pub fn vector(&self, v: Vec3) -> Vec3 {
        self.axes.map(|axis| v3::dot(axis, v))
    }

    /// A point of the tunnel in the design.
    pub fn point_back(&self, p: Vec3) -> Vec3 {
        v3::add(self.origin, self.vector_back(p))
    }

    /// A vector of the tunnel in the design.
    pub fn vector_back(&self, v: Vec3) -> Vec3 {
        let [x, y, z] = self.axes;
        v3::add(
            v3::add(v3::scale(x, v[0]), v3::scale(y, v[1])),
            v3::scale(z, v[2]),
        )
    }
}

/// The numbers of a problem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Numbers {
    /// The bodies' middle dimension (mm).
    pub length: f64,
    /// The area the wind sees (mm²).
    pub frontal_area: f64,
    pub reynolds: f64,
    pub mach: f64,
    /// The cells along the middle dimension, and their size (mm).
    pub cells_across: f64,
    pub cell_size: f64,
    /// Whether the flow's thin layer at the surface is resolved (the
    /// Reynolds number at most the square of the cells across), the Reynolds
    /// number is one the solver is held to, each body's own too, and the cells
    /// resolve every body.
    pub checked: bool,
    /// The first body the cells are too coarse for, in a flow whose Reynolds
    /// number is in the range.
    pub thin: Option<u32>,
}

impl Numbers {
    /// Why the drag is not checked, in words, with the bodies' names; none when
    /// it is.
    pub fn warning(&self, names: &[String]) -> Option<String> {
        if self.checked {
            return None;
        }
        Some(match self.thin {
            Some(body) => crate::results::too_thin(names.get(body as usize).map(String::as_str)),
            None => crate::results::NOT_CHECKED.to_owned(),
        })
    }
}

/// A problem laid out.
pub struct Tunnel {
    pub frame: Frame,
    pub numbers: Numbers,
    laid: Laid,
    /// The wind in cells per step.
    pub speed: f64,
    viscosity: f64,
    /// The bodies in the tunnel.
    pub(crate) bodies: Vec<Vec<[Vec3; 3]>>,
    ground: bool,
    /// The bodies' box in the tunnel.
    pub low: Vec3,
    pub high: Vec3,
}

/// The boxes' room around the body, from the finest: ahead, behind, to the
/// sides, in sizes of the body.
const ROOM: [[f64; 3]; 4] = [
    [0.2, 0.4, 0.2],
    [0.6, 2.4, 0.6],
    [1.5, 5.5, 1.75],
    [5.0, 12.0, 5.0],
];

fn refuse<T>(why: impl Into<String>) -> Result<T, FlowError> {
    Err(FlowError::Setup(why.into()))
}

impl Tunnel {
    /// Lays the tunnel out, refusing in words what cannot be solved.
    pub fn new(problem: &Problem) -> Result<Self, FlowError> {
        let Some(wind) = v3::unit(problem.direction) else {
            return refuse("the flow needs a direction");
        };
        if !(problem.speed.is_finite() && problem.speed > 0.0) {
            return refuse("the flow's speed must be positive");
        }
        let fluid = problem.fluid;
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !positive(fluid.density) || !positive(fluid.viscosity) || !positive(fluid.sound) {
            return refuse("the fluid's density and viscosity must be positive");
        }
        let count: usize = problem.bodies.iter().map(Vec::len).sum();
        if count == 0 {
            return refuse("the study has no body in the flow");
        }
        if !problem
            .bodies
            .iter()
            .flatten()
            .flatten()
            .flatten()
            .all(|v| v.is_finite())
        {
            return refuse("a body's surface has a point that is not finite");
        }
        if problem.bodies.iter().any(|body| volume(body) <= 0.0) {
            return refuse("a body does not enclose a volume: only solid bodies stand in the flow");
        }
        let up = if wind[2].abs() < 0.99 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        if problem.ground.is_some() && wind[2].abs() > 1e-6 {
            return refuse("the ground lies along X and Y: give the flow a direction along it");
        }
        let side = v3::unit(v3::cross(up, wind)).unwrap_or([0.0, 1.0, 0.0]);
        let axes = [wind, side, v3::cross(wind, side)];
        let turned = Frame {
            origin: [0.0; 3],
            axes,
        };
        let (low, high) = extent(
            problem
                .bodies
                .iter()
                .flatten()
                .flatten()
                .map(|p| turned.point(*p)),
        );
        let middle = [0, 1, 2].map(|d| 0.5 * (low[d] + high[d]));
        let frame = Frame {
            origin: turned.point_back(middle),
            axes,
        };
        let half = [0, 1, 2].map(|d| 0.5 * (high[d] - low[d]));
        let mut sizes = half.map(|h| 2.0 * h);
        sizes.sort_by(f64::total_cmp);
        let length = sizes[1];
        if !positive(length) {
            return refuse("the bodies have no size");
        }
        let bodies: Vec<Vec<[Vec3; 3]>> = problem
            .bodies
            .iter()
            .map(|body| body.iter().map(|t| t.map(|p| frame.point(p))).collect())
            .collect();

        let metres = length * 1e-3;
        let reynolds = fluid.density * problem.speed * metres / fluid.viscosity;
        let mach = problem.speed / fluid.sound;
        if mach > MOST_MACH {
            return refuse(format!(
                "the flow is {mach:.2} times as fast as sound: the external flow study holds the fluid at one density, which is right up to {MOST_MACH} times"
            ));
        }
        if reynolds < LEAST_REYNOLDS {
            return refuse(format!(
                "the flow is too slow and sticky for the external flow study (Reynolds number {reynolds:.2}, at least {LEAST_REYNOLDS})"
            ));
        }
        if let Detail::Cell(size) = problem.detail
            && !positive(size)
        {
            return refuse("the cell size must be positive");
        }
        let across = problem.detail.across(length);
        if across < CELLS_ACROSS.0 {
            return refuse(format!(
                "the cells are too large: {across:.1} across the bodies, at least {} are needed",
                CELLS_ACROSS.0
            ));
        }
        if across > CELLS_ACROSS.1 {
            return refuse(format!(
                "the cells are too small: {across:.0} across the bodies, at most {}",
                CELLS_ACROSS.1
            ));
        }
        let h = length / across;
        if let Some(gap) = problem.ground
            && !(gap.is_finite() && gap >= 2.0 * h)
        {
            return refuse(format!(
                "the gap to the ground must be at least two cells ({:.3} mm)",
                2.0 * h
            ));
        }
        // Rounding aside.
        let in_range = |reynolds: f64| {
            reynolds >= CHECKED.0 * (1.0 - 1e-6) && reynolds <= CHECKED.1 * (1.0 + 1e-6)
        };
        let resolved = reynolds <= across * across * (1.0 + 1e-6) && in_range(reynolds);
        let held = resolved
            && bodies
                .iter()
                .all(|body| in_range(reynolds * thin::middle(body) / length));
        // A body too small for the cells is told as that.
        let thin = resolved
            .then(|| thin::unresolved(&bodies, h))
            .flatten()
            .map(|body| body as u32);
        let speed = SPEED.min(MOST_VISCOSITY * reynolds / across);

        let floor = problem.ground.map(|gap| -half[2] - gap);
        let (laid, laid_low) = Laid::around(length, half, h, floor);
        Ok(Self {
            frame,
            numbers: Numbers {
                length,
                frontal_area: frontal_area(&bodies),
                reynolds,
                mach,
                cells_across: across,
                cell_size: h,
                checked: held && thin.is_none(),
                thin,
            },
            laid,
            speed,
            viscosity: speed * across / reynolds,
            bodies,
            // A ground below the tunnel is too far to be felt.
            ground: floor.is_some() && laid_low == 0,
            low: half.map(|v| -v),
            high: half,
        })
    }

    /// The cells the solve keeps, with the layers around the boxes.
    pub fn cells(&self) -> usize {
        self.laid.count()
    }

    /// The bytes a solve needs: the populations, what each cell is and the
    /// mean.
    pub fn memory(&self) -> u64 {
        const BYTES: usize = 27 * 4 + 4 + 16;
        (self.cells() * BYTES) as u64
    }

    /// The cell updates in one step of the outermost box.
    pub fn updates(&self) -> f64 {
        self.laid.updates()
    }

    /// The finest box's steps in one of the outermost.
    pub fn substeps(&self) -> usize {
        self.laid.substeps()
    }

    /// Lengths of the body the wind travels in one step of the outermost
    /// box.
    pub fn travel(&self) -> f64 {
        self.speed * self.substeps() as f64 / self.numbers.cells_across
    }

    /// The boxes ready to step.
    pub fn tank(&self) -> Result<Tank, FlowError> {
        self.tank_until(&|| false)
    }

    /// [`Tunnel::tank`] that ends with [`FlowError::Cancelled`] soon after
    /// `stop` says so, while it finds the bodies in each box's cells and
    /// fills them (mitcad#6426).
    pub fn tank_until(&self, stop: &dyn Fn() -> bool) -> Result<Tank, FlowError> {
        let wind = [self.speed, 0.0, 0.0];
        let far = || Side::Far(wind);
        let floor = if self.ground {
            Side::Wall(std::sync::Arc::new(move |_| wind))
        } else {
            far()
        };
        let bodies = |grid: &mitcad_voxel::VoxelGrid| cuts_until(grid, &self.bodies, stop);
        Tank::new_until(
            &Layout {
                origin: self.laid.origin,
                size: self.numbers.cell_size * self.substeps() as f64,
                cells: self.laid.cells,
                boxes: self.laid.boxes.clone(),
                sides: [[far(), Side::Outlet], [far(), far()], [floor, far()]],
                viscosity: self.viscosity,
                bodies: &bodies,
                start: stirred(self.speed, self.low, self.high, self.numbers.length),
                centre: [0.0; 3],
            },
            stop,
        )
    }
}

/// Boxes of cells laid around bodies.
#[derive(Clone, Debug)]
pub(crate) struct Laid {
    /// The outermost box in its cells, and each finer box in the cells of the
    /// one around it.
    pub cells: [usize; 3],
    pub boxes: Vec<([usize; 3], [usize; 3])>,
    /// The outermost box's lowest corner (mm from the bodies' middle).
    pub origin: Vec3,
}

impl Laid {
    /// The boxes around bodies of middle dimension `length` and half sizes
    /// `half`, with cells of `h` at them, down to a ground at `floor`; and the
    /// lowest layer along Z, counted from the bodies' middle or the ground.
    pub fn around(length: f64, half: Vec3, h: f64, floor: Option<f64>) -> (Self, i64) {
        // The boxes in the finest cells from the bodies' middle (from the
        // ground upwards), each on the cells of the box around it, which
        // leaves it two of them.
        let wide = length.max((4.0 * half[1] * half[2]).sqrt());
        let base = [0.0, 0.0, floor.unwrap_or(0.0)];
        let mut spans: Vec<([i64; 3], [i64; 3])> = Vec::with_capacity(ROOM.len());
        for (k, [ahead, behind, beside]) in ROOM.iter().enumerate() {
            let unit = if k < 2 { length } else { wide };
            let step = 1i64 << (k + 1).min(ROOM.len() - 1);
            let room = [[*ahead, *behind], [*beside, *beside], [*beside, *beside]];
            let mut low = [0i64; 3];
            let mut high = [0i64; 3];
            for d in 0..3 {
                let from = (-half[d] - room[d][0] * unit - base[d]) / h;
                let to = (half[d] + room[d][1] * unit - base[d]) / h;
                low[d] = (from / step as f64).floor() as i64 * step;
                high[d] = (to / step as f64).ceil() as i64 * step;
                if let Some((inner_low, inner_high)) = spans.last() {
                    // The cells of this box are 2^k; two of them, on steps.
                    let gap = 2i64 << k;
                    low[d] = low[d].min((inner_low[d] - gap).div_euclid(step) * step);
                    high[d] = high[d].max(-(-inner_high[d] - gap).div_euclid(step) * step);
                }
                if d == 2 && floor.is_some() && low[d] < 2 * step {
                    low[d] = 0;
                }
            }
            spans.push((low, high));
        }
        // From the ground every box around one that stands on it does too.
        if floor.is_some() {
            let mut stands = false;
            for (low, _) in &mut spans {
                stands |= low[2] <= 0;
                if stands {
                    low[2] = 0;
                }
            }
        }
        let outermost = ROOM.len() - 1;
        let (outer_low, outer_high) = spans[outermost];
        let coarse = 1i64 << outermost;
        let cells = [0, 1, 2].map(|d| ((outer_high[d] - outer_low[d]) / coarse) as usize);
        let boxes = (0..outermost)
            .rev()
            .map(|k| {
                let around = 1i64 << (k + 1);
                let (low, high) = spans[k];
                let (from, _) = spans[k + 1];
                (
                    [0, 1, 2].map(|d| ((low[d] - from[d]) / around) as usize),
                    [0, 1, 2].map(|d| ((high[d] - from[d]) / around) as usize),
                )
            })
            .collect();
        let origin = [0, 1, 2].map(|d| base[d] + outer_low[d] as f64 * h);
        (
            Self {
                cells,
                boxes,
                origin,
            },
            outer_low[2],
        )
    }

    /// The cells the solve keeps, with the layers around the boxes.
    pub fn count(&self) -> usize {
        let mut cells = self.cells;
        let mut total = cells.iter().map(|c| c + 2).product::<usize>();
        for (low, high) in &self.boxes {
            cells = [0, 1, 2].map(|d| 2 * (high[d] - low[d]));
            total += cells.iter().map(|c| c + 6).product::<usize>();
        }
        total
    }

    /// The cell updates in one step of the outermost box.
    pub fn updates(&self) -> f64 {
        let mut total = self.cells.iter().product::<usize>() as f64;
        for (k, (low, high)) in self.boxes.iter().enumerate() {
            let cells: usize = (0..3).map(|d| 2 * (high[d] - low[d])).product();
            total += cells as f64 * (2u64 << k) as f64;
        }
        total
    }

    /// The finest box's steps in one of the outermost.
    pub fn substeps(&self) -> usize {
        1 << self.boxes.len()
    }
}

/// The first state of the air in the tunnel: the wind (`speed` cells per
/// step), and right behind the bodies' box (`low` to `high`), 1.5 lengths deep,
/// half as much to the side and up besides.
///
/// Around a body that is even about the wind the even flow holds itself where
/// the real wake swings: rounding alone takes hundreds of lengths to start the
/// swing. Stirred like this a round bar's wake at a Reynolds number of 100
/// sheds evenly from 20 lengths on, and a wake that holds still is back in 10.
pub fn stirred(speed: f64, low: Vec3, high: Vec3, length: f64) -> Start {
    // At least a length across, for a body thinner than that.
    let across = |d: usize| {
        let middle = 0.5 * (low[d] + high[d]);
        let half = 0.5 * (high[d] - low[d]).max(length);
        [middle - half, middle + half]
    };
    let (side, up) = (across(1), across(2));
    Start::Stirred {
        wind: [speed, 0.0, 0.0],
        stirred: [speed, 0.5 * speed, 0.5 * speed],
        low: [high[0], side[0], up[0]],
        high: [high[0] + 1.5 * length, side[1], up[1]],
    }
}

/// The volume a closed surface encloses, positive with its triangles
/// counter-clockwise seen from outside.
pub(crate) fn volume(surface: &[[Vec3; 3]]) -> f64 {
    let Some(first) = surface.first() else {
        return 0.0;
    };
    let about = first[0];
    surface
        .iter()
        .map(|[a, b, c]| {
            let [a, b, c] = [a, b, c].map(|p| v3::sub(*p, about));
            v3::dot(a, v3::cross(b, c)) / 6.0
        })
        .sum()
}

/// The area the bodies cover seen along X: their triangles drawn on a
/// picture of a thousand cells a side.
fn frontal_area(bodies: &[Vec<[Vec3; 3]>]) -> f64 {
    const SIDE: usize = 1000;
    let (low, high) = extent(bodies.iter().flatten().flatten().copied());
    let size = [1, 2].map(|d| (high[d] - low[d]) / SIDE as f64);
    if size.iter().any(|s| *s <= 0.0) {
        return 0.0;
    }
    let mut covered = vec![false; SIDE * SIDE];
    for triangle in bodies.iter().flatten() {
        let p = triangle.map(|p| [(p[1] - low[1]) / size[0], (p[2] - low[2]) / size[1]]);
        let area =
            (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[1][1] - p[0][1]) * (p[2][0] - p[0][0]);
        if area == 0.0 {
            continue;
        }
        let range = |d: usize| {
            let from = p.iter().fold(f64::INFINITY, |m, q| m.min(q[d]));
            let to = p.iter().fold(f64::NEG_INFINITY, |m, q| m.max(q[d]));
            let from = (from - 0.5).ceil().max(0.0) as usize;
            let to = (to - 0.5).floor();
            from..if to < 0.0 {
                from
            } else {
                (to as usize + 1).min(SIDE)
            }
        };
        for j in range(1) {
            let y = j as f64 + 0.5;
            for i in range(0) {
                let x = i as f64 + 0.5;
                let within = (0..3).all(|k| {
                    let (a, b) = (p[k], p[(k + 1) % 3]);
                    ((b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])) * area >= 0.0
                });
                if within {
                    covered[i + SIDE * j] = true;
                }
            }
        }
    }
    covered.iter().filter(|c| **c).count() as f64 * size[0] * size[1]
}
