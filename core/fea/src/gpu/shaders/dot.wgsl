// SPDX-License-Identifier: MIT
// A dot product's partial sums, one per workgroup (a grid-stride loop over
// the vectors, then a tree in the workgroup).

@group(0) @binding(1) var<storage, read> a: array<f32>;
@group(0) @binding(2) var<storage, read> b: array<f32>;
@group(0) @binding(3) var<storage, read_write> partials: array<f32>;

var<workgroup> sums: array<f32, 256>;

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let stride = groups.x * 256u;
    var s = 0.0;
    for (var i = wid.x * 256u + lid; i < params.n; i = i + stride) {
        s = s + a[i] * b[i];
    }
    sums[lid] = s;
    workgroupBarrier();
    for (var h = 128u; h > 0u; h = h >> 1u) {
        if (lid < h) {
            sums[lid] = sums[lid] + sums[lid + h];
        }
        workgroupBarrier();
    }
    if (lid == 0u) {
        partials[wid.x] = sums[0];
    }
}
