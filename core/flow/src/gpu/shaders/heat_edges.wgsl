// SPDX-License-Identifier: MIT
// The places around the outermost box (heat_cpu.rs, edges). Four words each: the
// place, the cell its air comes by, the face with what lies beyond it (0: that
// cell's air, 1: the surrounding air where it comes in, 2: a wall) above its
// three bits, and a wall's temperature.

@group(0) @binding(0) var<storage, read> edges: array<vec4<u32>>;
@group(0) @binding(1) var<storage, read_write> t: array<f32>;
@group(0) @binding(2) var<storage, read_write> air: array<vec4<f32>>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let k = (wid.x + wid.y * groups.x) * 64u + lid;
    if (k >= arrayLength(&edges)) {
        return;
    }
    let edge = edges[k];
    let place = edge.x;
    let beyond = edge.z >> 3u;
    if (beyond == 2u) {
        t[place] = bitcast<f32>(edge.w);
        return;
    }
    let value = air[edge.y];
    air[place] = value;
    let face = edge.z & 7u;
    let along = value[face / 2u];
    let out = select(-along, along, (face & 1u) == 1u);
    t[place] = select(0.0, t[edge.y], beyond == 0u || out > 0.0);
}
