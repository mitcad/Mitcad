// SPDX-License-Identifier: MIT
// A box's heat (mitcad#6431; heat.rs says what each value is).

struct Heat {
    // The cells with the layers around them.
    cells: vec3<u32>,
    // 1: the mean takes this step's temperatures.
    average: u32,
    // The air's diffusivity in cells squared per step.
    alpha: f32,
    // The surroundings' kelvins.
    ambient: f32,
    // The records of the bodies' cells, and the pieces of the box's sides.
    solids: u32,
    seams: u32,
}

// A cell's kind: not stepped, air among air, or its record's number from OWN.
const AIR = 1u;
const OWN = 2u;

// A record: its cell, its bits, its body, its seam, the heat through its six
// faces, the heat made in it, what it radiates, its capacity.
const CELL_WORDS = 13u;
const FLOWS = 0u;
const BEHIND = 6u;
const SEAM = 12u;
const AIRY = 20u;
const TOUCH = 26u;
const HELD = 524288u;

// The step to the neighbour over a face (u32 wraps on purpose).
fn over(cells: vec3<u32>, face: u32) -> u32 {
    var strides = vec3<u32>(1u, cells.x, cells.x * cells.y);
    let stride = strides[face / 2u];
    return select(0u - stride, stride, (face & 1u) == 1u);
}

// What a cell radiates in a step, and what a kelvin more would add.
fn radiated(loss: f32, warm: f32, ambient: f32) -> vec2<f32> {
    let kelvin = warm + ambient;
    return vec2<f32>(
        loss * warm * (kelvin + ambient) * (kelvin * kelvin + ambient * ambient),
        4.0 * loss * kelvin * kelvin * kelvin);
}
