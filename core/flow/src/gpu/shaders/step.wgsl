// SPDX-License-Identifier: MIT
// One step of a box (cpu.rs, step_part). The lines between the marks are
// written by shaders.rs: the 27 populations are read into `m0` to `m26`,
// collided and stored without an array between.

@group(0) @binding(0) var<uniform> level: Level;
@group(0) @binding(1) var<storage, read_write> f: array<f32>;
@group(0) @binding(2) var<storage, read> kinds: array<u32>;
@group(0) @binding(3) var<storage, read> walls: array<u32>;
@group(0) @binding(4) var<storage, read_write> back: array<f32>;
@group(0) @binding(5) var<storage, read_write> sums: array<vec4<f32>>;
//@pushed

// Where a third-order cumulant is large its rate goes to 1 (collide.rs).
const LIMIT = 0.01;

fn relaxed(value: f32, rate: f32) -> f32 {
    let size = abs(value);
    let limited = rate + (1.0 - rate) * (size / (size + LIMIT));
    return value - limited * value;
}

// What a wall at `q` along a direction sends back: the population before
// and after the collision, and the opposite one after it.
fn reflected(q: f32, before: f32, after: f32, opposite: f32) -> f32 {
    return ((1.0 - q) * before + q * after + q * opposite) / (1.0 + q);
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = id + vec3<u32>(1u);
    if (any(at + vec3<u32>(1u) >= level.cells)) {
        return;
    }
    let nx = level.cells.x;
    let plane = nx * level.cells.y;
    let n = plane * level.cells.z;
    let cell = at.x + nx * at.y + plane * at.z;
    let kind = kinds[cell];
    if (kind == SKIP) {
        return;
    }
    let odd = level.odd == 1u;
    let wall = kind >= WALL;
    var wall_at = 0u;
    var back_at = 0u;
    var ghost = kind == GHOST;
    if (wall) {
        wall_at = (kind - WALL) * WALL_WORDS;
        back_at = (kind - WALL) * 27u;
        ghost = walls[wall_at + WALL_GHOST] == 1u;
    }
    //@places
    //@read
    if (wall) {
        //@returned
    }
    if (!ghost) {
        //@collide
        //@kept
        if (level.average == 1u) {
            sums[cell] += vec4<f32>(drho, u, v, w);
        }
    }
    if (wall) {
        //@before
        //@reflect
    }
    //@store
}
