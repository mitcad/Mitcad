// SPDX-License-Identifier: MIT
// The voxel system's matrix-free product, one node per invocation (the
// numbering of core/fea/src/voxel.rs): voxels n x m x k, per node the held
// components' bits; held inputs count as zero, held rows are the
// identity's.

@group(0) @binding(1) var<storage, read> element: array<f32>;
@group(0) @binding(2) var<storage, read> factors: array<f32>;
@group(0) @binding(3) var<storage, read> held: array<u32>;
@group(0) @binding(4) var<storage, read> x: array<f32>;
@group(0) @binding(5) var<storage, read_write> y: array<f32>;

fn masked(node: u32, c: u32, bits: u32) -> f32 {
    if ((bits & (1u << c)) != 0u) {
        return 0.0;
    }
    return x[3u * node + c];
}

@compute @workgroup_size(256)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let node = element_index(lid, wid, groups);
    let nx = params.n;
    let ny = params.m;
    let nz = params.k;
    let px = nx + 1u;
    let py = ny + 1u;
    if (node >= px * py * (nz + 1u)) {
        return;
    }
    let i = node % px;
    let j = (node / px) % py;
    let l = node / (px * py);
    var sum = vec3<f32>(0.0, 0.0, 0.0);
    for (var local = 0u; local < 8u; local = local + 1u) {
        let ox = local & 1u;
        let oy = (local >> 1u) & 1u;
        let oz = (local >> 2u) & 1u;
        if (i < ox || j < oy || l < oz) {
            continue;
        }
        let ci = i - ox;
        let cj = j - oy;
        let cl = l - oz;
        if (ci >= nx || cj >= ny || cl >= nz) {
            continue;
        }
        let factor = factors[ci + nx * (cj + ny * cl)];
        if (factor == 0.0) {
            continue;
        }
        for (var other = 0u; other < 8u; other = other + 1u) {
            let corner = (ci + (other & 1u)) + px * ((cj + ((other >> 1u) & 1u)) + py * (cl + ((other >> 2u) & 1u)));
            let bits = held[corner];
            let xb = vec3<f32>(masked(corner, 0u, bits), masked(corner, 1u, bits), masked(corner, 2u, bits));
            for (var c = 0u; c < 3u; c = c + 1u) {
                let row = (3u * local + c) * 24u + 3u * other;
                sum[c] = sum[c] + factor * (element[row] * xb.x + element[row + 1u] * xb.y + element[row + 2u] * xb.z);
            }
        }
    }
    let bits = held[node];
    for (var c = 0u; c < 3u; c = c + 1u) {
        if ((bits & (1u << c)) != 0u) {
            y[3u * node + c] = x[3u * node + c];
        } else {
            y[3u * node + c] = sum[c];
        }
    }
}
