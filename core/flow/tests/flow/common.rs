// SPDX-License-Identifier: MIT
//! Bodies and set-ups the tests share.

use std::sync::Arc;

use mitcad_flow::tank::{Cuts, Layout, Side, Start};
use mitcad_flow::{Air, Detail, Problem, Travel};
use mitcad_vec3::{self as v3, Vec3};
use mitcad_voxel::VoxelGrid;

pub type Body = Vec<[Vec3; 3]>;

/// A sphere of a diameter about a point.
pub fn sphere(diameter: f64, centre: Vec3) -> Body {
    const ROUND: usize = 96;
    const DOWN: usize = 48;
    let at = |i: usize, j: usize| -> Vec3 {
        let turn = std::f64::consts::TAU * (i % ROUND) as f64 / ROUND as f64;
        let down = std::f64::consts::PI * j as f64 / DOWN as f64;
        // The poles are one point each.
        let ring = if j == 0 || j == DOWN { 0.0 } else { down.sin() };
        v3::add_scaled(
            centre,
            [ring * turn.cos(), ring * turn.sin(), down.cos()],
            0.5 * diameter,
        )
    };
    let mut out = Vec::new();
    for j in 0..DOWN {
        for i in 0..ROUND {
            let [a, b, c, d] = [at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)];
            if j + 1 < DOWN {
                out.push([a, b, c]);
            }
            if j > 0 {
                out.push([a, c, d]);
            }
        }
    }
    out
}

/// A box between two corners.
pub fn block(low: Vec3, high: Vec3) -> Body {
    let corner = |x: usize, y: usize, z: usize| -> Vec3 {
        [
            [low[0], high[0]][x],
            [low[1], high[1]][y],
            [low[2], high[2]][z],
        ]
    };
    let quads = [
        [
            corner(0, 0, 0),
            corner(0, 1, 0),
            corner(1, 1, 0),
            corner(1, 0, 0),
        ],
        [
            corner(0, 0, 1),
            corner(1, 0, 1),
            corner(1, 1, 1),
            corner(0, 1, 1),
        ],
        [
            corner(0, 0, 0),
            corner(1, 0, 0),
            corner(1, 0, 1),
            corner(0, 0, 1),
        ],
        [
            corner(0, 1, 0),
            corner(0, 1, 1),
            corner(1, 1, 1),
            corner(1, 1, 0),
        ],
        [
            corner(0, 0, 0),
            corner(0, 0, 1),
            corner(0, 1, 1),
            corner(0, 1, 0),
        ],
        [
            corner(1, 0, 0),
            corner(1, 1, 0),
            corner(1, 1, 1),
            corner(1, 0, 1),
        ],
    ];
    quads
        .iter()
        .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]])
        .collect()
}

/// A round rod along Z.
pub fn rod(diameter: f64, centre: [f64; 2], from: f64, to: f64) -> Body {
    const ROUND: usize = 360;
    let at = |i: usize, z: f64| -> Vec3 {
        let turn = std::f64::consts::TAU * (i % ROUND) as f64 / ROUND as f64;
        [
            centre[0] + 0.5 * diameter * turn.cos(),
            centre[1] + 0.5 * diameter * turn.sin(),
            z,
        ]
    };
    let mut out = Vec::new();
    for i in 0..ROUND {
        let [a, b, c, d] = [at(i, from), at(i + 1, from), at(i + 1, to), at(i, to)];
        out.extend([[a, b, c], [a, c, d]]);
        out.push([[centre[0], centre[1], from], b, a]);
        out.push([[centre[0], centre[1], to], d, c]);
    }
    out
}

/// A body in a wind along X at a Reynolds number on `length` (mm).
pub fn wind(body: Body, length: f64, reynolds: f64, cells: f64) -> Problem {
    let (density, speed) = (1.2, 10.0);
    Problem {
        bodies: vec![body],
        direction: [1.0, 0.0, 0.0],
        speed,
        fluid: Air {
            density,
            viscosity: density * speed * length * 1e-3 / reynolds,
            sound: 340.0,
        },
        ground: None,
        detail: Detail::Cell(length / cells),
    }
}

/// A shorter solve than the published one, for steady flows.
pub const SHORT: Travel = Travel {
    settle: 14.0,
    window: 3.0,
    most: 20.0,
    slow: 20.0,
};

/// No bodies.
pub fn empty(grid: &VoxelGrid) -> Cuts {
    Cuts {
        solid: vec![false; grid.cell_count()],
        links: Default::default(),
    }
}

/// One box of unit cells from the origin.
pub fn single<'a>(
    cells: [usize; 3],
    sides: [[Side; 2]; 3],
    viscosity: f64,
    bodies: &'a dyn Fn(&VoxelGrid) -> Cuts,
    start: Start,
) -> Layout<'a> {
    Layout {
        origin: [0.0; 3],
        size: 1.0,
        cells,
        boxes: Vec::new(),
        sides,
        viscosity,
        bodies,
        start,
        centre: [0.0; 3],
    }
}

/// Every side joined to the opposite one.
pub fn periodic() -> [[Side; 2]; 3] {
    [0, 1, 2].map(|_| [Side::Periodic, Side::Periodic])
}

/// A wall moving at a velocity.
pub fn moving(u: [f64; 3]) -> Side {
    Side::Wall(Arc::new(move |_| u))
}

/// How far `value` is from `expected`, as a share of it.
pub fn off(value: f64, expected: f64) -> f64 {
    (value - expected).abs() / expected.abs()
}
