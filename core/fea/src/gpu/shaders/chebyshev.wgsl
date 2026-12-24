// SPDX-License-Identifier: MIT
// A Chebyshev smoothing step: d = c2 D^-1 r (mode 0, the first step) or
// d = c1 d + c2 D^-1 r, then x += d.

@group(0) @binding(1) var<storage, read> inverse: array<f32>;
@group(0) @binding(2) var<storage, read> r: array<f32>;
@group(0) @binding(3) var<storage, read_write> d: array<f32>;
@group(0) @binding(4) var<storage, read_write> x: array<f32>;

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let i = element_index(lid, wid, groups);
    if (i >= params.n) {
        return;
    }
    var change = params.c2 * inverse[i] * r[i];
    if (params.mode != 0u) {
        change = change + params.c1 * d[i];
    }
    d[i] = change;
    x[i] = x[i] + change;
}
