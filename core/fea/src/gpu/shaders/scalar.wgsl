// SPDX-License-Identifier: MIT
// Sums m partial sums and updates conjugate gradients' scalars: 0 rz, 1 pq,
// 2 alpha, 3 beta, 4 rr, 5 broken down, 6 converged, 7 iterations. Modes:
// 0 rz of the start (the flags and the count reset), 1 pq and alpha, 2 rr
// of an iteration (counted; converged when rr <= c0), 3 the new rz and
// beta, 4 rr of the start. One workgroup.

@group(0) @binding(1) var<storage, read> partials: array<f32>;
@group(0) @binding(2) var<storage, read_write> scalars: array<f32>;

var<workgroup> sums: array<f32, 256>;

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32) {
    var s = 0.0;
    for (var i = lid; i < params.m; i = i + 256u) {
        s = s + partials[i];
    }
    sums[lid] = s;
    workgroupBarrier();
    for (var h = 128u; h > 0u; h = h >> 1u) {
        if (lid < h) {
            sums[lid] = sums[lid] + sums[lid + h];
        }
        workgroupBarrier();
    }
    if (lid != 0u) {
        return;
    }
    let v = sums[0];
    let done = scalars[5] > 0.5 || scalars[6] > 0.5;
    switch params.mode {
        case 0u: {
            scalars[0] = v;
            scalars[5] = 0.0;
            scalars[6] = 0.0;
            scalars[7] = 0.0;
            if (!finite(v)) {
                scalars[5] = 1.0;
            }
        }
        case 1u: {
            scalars[1] = v;
            if (done) {
                scalars[2] = 0.0;
            } else if (!finite(v) || v <= 0.0 || !finite(scalars[0]) || scalars[0] <= 0.0) {
                scalars[5] = 1.0;
                scalars[2] = 0.0;
            } else {
                scalars[2] = scalars[0] / v;
            }
        }
        case 2u: {
            scalars[4] = v;
            if (!done) {
                scalars[7] = scalars[7] + 1.0;
                if (!finite(v)) {
                    scalars[5] = 1.0;
                } else if (v <= params.c0) {
                    scalars[6] = 1.0;
                }
            }
        }
        case 3u: {
            if (done || !finite(v) || scalars[0] <= 0.0) {
                scalars[3] = 0.0;
            } else {
                scalars[3] = v / scalars[0];
            }
            scalars[0] = v;
        }
        default: {
            scalars[4] = v;
            if (!finite(v)) {
                scalars[5] = 1.0;
            } else if (v <= params.c0) {
                scalars[6] = 1.0;
            }
        }
    }
}
