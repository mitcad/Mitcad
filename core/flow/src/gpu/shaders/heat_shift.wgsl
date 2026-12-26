// SPDX-License-Identifier: MIT
// Moves each body's temperature by its own amount (heat_cpu.rs, adjust).

@group(0) @binding(0) var<uniform> heat: Heat;
@group(0) @binding(1) var<storage, read> records: array<u32>;
@group(0) @binding(2) var<storage, read> shifts: array<f32>;
@group(0) @binding(3) var<storage, read_write> t: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let k = (wid.x + wid.y * groups.x) * 64u + lid;
    if (k >= heat.solids) {
        return;
    }
    let own = k * CELL_WORDS;
    t[records[own]] += shifts[records[own + 2u]];
}
