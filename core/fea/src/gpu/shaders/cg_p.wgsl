// SPDX-License-Identifier: MIT
// Conjugate gradients' new direction p = z + beta p (beta in the scalars),
// or p = z (mode 1, the first).

@group(0) @binding(1) var<storage, read> scalars: array<f32>;
@group(0) @binding(2) var<storage, read> z: array<f32>;
@group(0) @binding(3) var<storage, read_write> p: array<f32>;

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let i = element_index(lid, wid, groups);
    if (i < params.n) {
        if (params.mode == 1u) {
            p[i] = z[i];
        } else {
            p[i] = z[i] + scalars[3] * p[i];
        }
    }
}
