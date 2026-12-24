// SPDX-License-Identifier: MIT
// Sparse product in compressed rows, 32 invocations per row (eight rows a
// workgroup): y = A x (mode 0), y += A x (mode 1), y = b - A x (mode 2).

@group(0) @binding(1) var<storage, read> row_start: array<u32>;
@group(0) @binding(2) var<storage, read> cols: array<u32>;
@group(0) @binding(3) var<storage, read> vals: array<f32>;
@group(0) @binding(4) var<storage, read> x: array<f32>;
@group(0) @binding(5) var<storage, read> b: array<f32>;
@group(0) @binding(6) var<storage, read_write> y: array<f32>;

var<workgroup> partial: array<f32, 256>;

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let lane = lid % 32u;
    let row = (wid.x + wid.y * groups.x) * 8u + lid / 32u;
    var sum = 0.0;
    if (row < params.n) {
        let end = row_start[row + 1u];
        for (var e = row_start[row] + lane; e < end; e = e + 32u) {
            sum = sum + vals[e] * x[cols[e]];
        }
    }
    partial[lid] = sum;
    workgroupBarrier();
    for (var s = 16u; s > 0u; s = s >> 1u) {
        if (lane < s) {
            partial[lid] = partial[lid] + partial[lid + s];
        }
        workgroupBarrier();
    }
    if (lane == 0u && row < params.n) {
        let ax = partial[lid];
        if (params.mode == 0u) {
            y[row] = ax;
        } else if (params.mode == 1u) {
            y[row] = y[row] + ax;
        } else {
            y[row] = b[row] - ax;
        }
    }
}
