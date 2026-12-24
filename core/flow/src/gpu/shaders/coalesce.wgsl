// SPDX-License-Identifier: MIT
// Hands what left the finer box to the outer cells beside it: the mean of
// the eight ghost cells in each (cpu.rs, coalesce). Three words each: the
// outer cell, the lowest of its ghost cells, and a bit per direction that
// arrives from under the finer box.

struct Pair {
    outer: Level,
    inner: Level,
}

@group(0) @binding(0) var<uniform> pair: Pair;
@group(0) @binding(1) var<storage, read_write> f: array<f32>;
@group(0) @binding(2) var<storage, read> from_inner: array<f32>;
@group(0) @binding(3) var<storage, read> beside: array<u32>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let k = (wid.x + wid.y * groups.x) * 64u + lid;
    if (3u * k + 2u >= arrayLength(&beside)) {
        return;
    }
    let cell = beside[3u * k];
    let ghosts = beside[3u * k + 1u];
    let mask = beside[3u * k + 2u];
    let inner = pair.inner.cells;
    let plane = inner.x * inner.y;
    for (var i = 0u; i < 27u; i++) {
        if (((mask >> i) & 1u) == 0u) {
            continue;
        }
        var sum = 0.0;
        for (var c = 0u; c < 8u; c++) {
            let at = ghosts + (c & 1u) + inner.x * ((c >> 1u) & 1u) + plane * (c >> 2u);
            sum += from_inner[leaving(inner, pair.inner.odd, at, i)];
        }
        let under = neighbour(pair.outer.cells, cell, 26u - i);
        f[leaving(pair.outer.cells, pair.outer.odd, under, i)] = 0.125 * sum;
    }
}
