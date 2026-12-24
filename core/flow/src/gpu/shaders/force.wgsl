// SPDX-License-Identifier: MIT
// The force and torque on the bodies at a box's last step (cpu.rs,
// add_force), summed over each workgroup's wall cells. `level.odd` is the
// box's parity after the step.

@group(0) @binding(0) var<uniform> level: Level;
@group(0) @binding(1) var<storage, read> f: array<f32>;
@group(0) @binding(2) var<storage, read> walls: array<u32>;
@group(0) @binding(3) var<storage, read> back: array<f32>;
// Two of four words per workgroup: the force, the torque.
@group(0) @binding(4) var<storage, read_write> partials: array<vec4<f32>>;

var<workgroup> forces: array<vec3<f32>, 64>;
var<workgroup> torques: array<vec3<f32>, 64>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let group = wid.x + wid.y * groups.x;
    let k = group * 64u + lid;
    var force = vec3<f32>(0.0);
    var torque = vec3<f32>(0.0);
    if (k < level.walls) {
        let w = k * WALL_WORDS;
        let body = walls[w + WALL_BODY];
        if (body != 0u && walls[w + WALL_GHOST] == 0u) {
            let cell = walls[w + WALL_CELL];
            let row = cell / level.cells.x;
            let at = vec3<u32>(cell % level.cells.x, row % level.cells.y, row / level.cells.y);
            let middle = vec3<f32>(at) - level.centre;
            for (var i = 0u; i < 27u; i++) {
                if (((body >> i) & 1u) == 0u) {
                    continue;
                }
                let c = direction(i);
                let q = bitcast<f32>(walls[w + i]);
                let amount = f[leaving(level.cells, level.odd, cell, i)] + back[k * 27u + 26u - i];
                force += amount * c;
                torque += cross(middle + q * c, amount * c);
            }
        }
    }
    forces[lid] = force;
    torques[lid] = torque;
    workgroupBarrier();
    for (var h = 32u; h > 0u; h = h >> 1u) {
        if (lid < h) {
            forces[lid] = forces[lid] + forces[lid + h];
            torques[lid] = torques[lid] + torques[lid + h];
        }
        workgroupBarrier();
    }
    if (lid == 0u) {
        partials[2u * group] = vec4<f32>(forces[0], 0.0);
        partials[2u * group + 1u] = vec4<f32>(torques[0], 0.0);
    }
}
