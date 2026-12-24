// SPDX-License-Identifier: MIT
// Hands what left the outer cells to the finer box's ghost cells, along the
// outer cells' slopes (cpu.rs, explode), and has the walls beside a ghost
// cell send it back. Three words each: the ghost cell, its outer cell, and
// a bit per axis for the half it lies in, the lower and the upper
// neighbour the slope can use.

struct Pair {
    outer: Level,
    inner: Level,
}

@group(0) @binding(0) var<uniform> pair: Pair;
@group(0) @binding(1) var<storage, read> from_outer: array<f32>;
@group(0) @binding(2) var<storage, read_write> f: array<f32>;
@group(0) @binding(3) var<storage, read> ghosts: array<u32>;
@group(0) @binding(4) var<storage, read> kinds: array<u32>;
@group(0) @binding(5) var<storage, read> walls: array<u32>;
@group(0) @binding(6) var<storage, read_write> back: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let k = (wid.x + wid.y * groups.x) * 64u + lid;
    if (3u * k + 2u >= arrayLength(&ghosts)) {
        return;
    }
    let ghost = ghosts[3u * k];
    let place = ghosts[3u * k + 1u];
    let bits = ghosts[3u * k + 2u];
    let outer = pair.outer.cells;
    let odd = pair.outer.odd;
    let strides = vec3<u32>(1u, outer.x, outer.x * outer.y);
    var low = vec3<u32>(place);
    var high = vec3<u32>(place);
    var share = vec3<f32>(0.0);
    for (var d = 0u; d < 3u; d++) {
        let lower = (bits >> (3u + d)) & 1u;
        let upper = (bits >> (6u + d)) & 1u;
        low[d] = place - lower * strides[d];
        high[d] = place + upper * strides[d];
        if (lower + upper > 0u) {
            let side = select(-0.25, 0.25, ((bits >> d) & 1u) == 1u);
            share[d] = side / f32(lower + upper);
        }
    }
    var left: array<f32, 27>;
    for (var i = 0u; i < 27u; i++) {
        var value = from_outer[leaving(outer, odd, place, i)];
        for (var d = 0u; d < 3u; d++) {
            value += share[d] * (from_outer[leaving(outer, odd, high[d], i)]
                - from_outer[leaving(outer, odd, low[d], i)]);
        }
        left[i] = value;
        f[leaving(pair.inner.cells, pair.inner.odd, ghost, i)] = value;
    }
    let kind = kinds[ghost];
    if (kind < WALL) {
        return;
    }
    let w = (kind - WALL) * WALL_WORDS;
    let b = (kind - WALL) * 27u;
    for (var i = 0u; i < 27u; i++) {
        let q = bitcast<f32>(walls[w + i]);
        if (q >= 0.0) {
            let j = 26u - i;
            back[b + j] = (left[i] + q * left[j]) / (1.0 + q)
                + bitcast<f32>(walls[w + WALL_ADD + j]);
        }
    }
}
