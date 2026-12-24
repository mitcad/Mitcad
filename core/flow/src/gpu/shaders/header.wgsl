// SPDX-License-Identifier: MIT
// What every kernel of the airflow solver shares (mitcad#6076): a box's
// sizes and rates, the lattice's directions, and where a cell's populations
// lie in one copy of the data (lattice.rs).

struct Level {
    // The cells with the layers around them.
    cells: vec3<u32>,
    // Whether the box has taken an odd number of steps.
    odd: u32,
    // The relaxation rates: the viscosity's, then the third order's.
    rates: vec4<f32>,
    // The torques' centre in cells, and a force in the finest ones.
    centre: vec3<f32>,
    force_scale: f32,
    // A torque in the finest cells; 1: the mean takes this step's flow; the
    // number of wall cells; 1: the last box whose force is added.
    torque_scale: f32,
    average: u32,
    walls: u32,
    last: u32,
}

const FLUID = 0u;
const SKIP = 1u;
const GHOST = 2u;
const WALL = 3u;

// A wall cell's words: the wall's share along each direction, what a moving
// wall adds, its cell, the directions that belong to a body, 1 for a ghost.
const WALL_WORDS = 57u;
const WALL_ADD = 27u;
const WALL_CELL = 54u;
const WALL_BODY = 55u;
const WALL_GHOST = 56u;

fn count_of(cells: vec3<u32>) -> u32 {
    return cells.x * cells.y * cells.z;
}

// The steps along a direction, each 0, 1 or 2 (one more than -1, 0, 1).
fn steps_of(i: u32) -> vec3<u32> {
    return vec3<u32>(i % 3u, (i / 3u) % 3u, i / 9u);
}

fn direction(i: u32) -> vec3<f32> {
    return vec3<f32>(steps_of(i)) - vec3<f32>(1.0);
}

// The index of the neighbour of `cell` along `i` (u32 wraps on purpose).
fn neighbour(cells: vec3<u32>, cell: u32, i: u32) -> u32 {
    let plane = cells.x * cells.y;
    let s = steps_of(i);
    return (cell + s.x + cells.x * s.y + plane * s.z) - (1u + cells.x + plane);
}

// The place of the population that left `cell` along `i` at its last step.
fn leaving(cells: vec3<u32>, odd: u32, cell: u32, i: u32) -> u32 {
    let array_index = select(i, 26u - i, odd == 1u);
    var at = cell;
    if (i < 13u) {
        at = neighbour(cells, cell, i);
    }
    return array_index * count_of(cells) + at;
}
