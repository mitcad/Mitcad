// SPDX-License-Identifier: MIT
// The density less 1 and the velocity of every cell from what left it at
// its last step (cpu.rs, now).

@group(0) @binding(0) var<uniform> level: Level;
@group(0) @binding(1) var<storage, read> f: array<f32>;
@group(0) @binding(2) var<storage, read> kinds: array<u32>;
@group(0) @binding(3) var<storage, read_write> flow: array<vec4<f32>>;

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = id + vec3<u32>(1u);
    if (any(at + vec3<u32>(1u) >= level.cells)) {
        return;
    }
    let cell = at.x + level.cells.x * (at.y + level.cells.y * at.z);
    if (kinds[cell] == SKIP) {
        return;
    }
    var drho = 0.0;
    var j = vec3<f32>(0.0);
    for (var i = 0u; i < 27u; i++) {
        let v = f[leaving(level.cells, level.odd, cell, i)];
        drho += v;
        j += direction(i) * v;
    }
    flow[cell] = vec4<f32>(drho, j / (1.0 + drho));
}
