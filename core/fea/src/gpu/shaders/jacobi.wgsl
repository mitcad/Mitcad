// SPDX-License-Identifier: MIT
// The diagonal preconditioner: z = D^-1 r.

@group(0) @binding(1) var<storage, read> inverse: array<f32>;
@group(0) @binding(2) var<storage, read> r: array<f32>;
@group(0) @binding(3) var<storage, read_write> z: array<f32>;

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let i = element_index(lid, wid, groups);
    if (i < params.n) {
        z[i] = inverse[i] * r[i];
    }
}
