// SPDX-License-Identifier: MIT
// The multigrid's coarsest level solved with its dense factor in one
// workgroup: x = L^-T D^+ L^-1 b with the unit lower factor L by columns
// (lt[i n + k] = L[k][i]) and by rows (l[i n + k] = L[i][k]) and the pivots'
// inverses (0 where a pivot was left out). At most 3072 rows (the
// multigrid factorises at most 3000).

@group(0) @binding(1) var<storage, read> lt: array<f32>;
@group(0) @binding(2) var<storage, read> l: array<f32>;
@group(0) @binding(3) var<storage, read> dinv: array<f32>;
@group(0) @binding(4) var<storage, read> b: array<f32>;
@group(0) @binding(5) var<storage, read_write> x: array<f32>;

var<workgroup> xs: array<f32, 3072>;

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32) {
    let n = params.n;
    for (var i = lid; i < n; i = i + 256u) {
        xs[i] = b[i];
    }
    workgroupBarrier();
    // Forward: each solved entry taken out of the rows below it.
    for (var i = 0u; i < n; i = i + 1u) {
        let xi = xs[i];
        for (var k = i + 1u + lid; k < n; k = k + 256u) {
            xs[k] = xs[k] - lt[i * n + k] * xi;
        }
        workgroupBarrier();
    }
    for (var i = lid; i < n; i = i + 256u) {
        xs[i] = xs[i] * dinv[i];
    }
    workgroupBarrier();
    // Backward with the transpose: each solved entry taken out of the rows
    // above it.
    for (var j = 0u; j < n; j = j + 1u) {
        let i = n - 1u - j;
        let xi = xs[i];
        for (var k = lid; k < i; k = k + 256u) {
            xs[k] = xs[k] - l[i * n + k] * xi;
        }
        workgroupBarrier();
    }
    for (var i = lid; i < n; i = i + 256u) {
        x[i] = xs[i];
    }
}
