// SPDX-License-Identifier: MIT
// y = c0.

@group(0) @binding(1) var<storage, read_write> y: array<f32>;

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let i = element_index(lid, wid, groups);
    if (i < params.n) {
        y[i] = params.c0;
    }
}
