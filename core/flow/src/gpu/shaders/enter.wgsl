// SPDX-License-Identifier: MIT
// Puts what arrives from outside the outermost box in its places
// (cpu.rs, enter). Four words each: the cell, the direction, what it is,
// and its value or the cell it comes from.

@group(0) @binding(0) var<uniform> level: Level;
@group(0) @binding(1) var<storage, read_write> f: array<f32>;
@group(0) @binding(2) var<storage, read> bounds: array<vec4<u32>>;

const FAR = 0u;
const OUTLET = 1u;
const PRESSURE = 2u;
const SOUND = 0.57735026;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let k = (wid.x + wid.y * groups.x) * 64u + lid;
    if (k >= arrayLength(&bounds)) {
        return;
    }
    let bound = bounds[k];
    let cell = bound.x;
    let i = bound.y;
    var value = 0.0;
    if (bound.z == FAR) {
        value = bitcast<f32>(bound.w);
    } else if (bound.z == OUTLET) {
        let here = f[leaving(level.cells, level.odd, cell, i)];
        let up = f[leaving(level.cells, level.odd, bound.w, i)];
        value = SOUND * up + (1.0 - SOUND) * here;
    } else if (bound.z == PRESSURE) {
        var drho = 0.0;
        var j = vec3<f32>(0.0);
        for (var a = 0u; a < 27u; a++) {
            let v = f[leaving(level.cells, level.odd, cell, a)];
            drho += v;
            j += direction(a) * v;
        }
        let u = j / (1.0 + drho);
        let c = direction(i);
        let cu = dot(c, u);
        // The direction's weight: 8, 4, 2 or 1 over 216 by its length.
        let steps = u32(dot(c, c));
        var weights = array<f32, 4>(8.0 / 27.0, 2.0 / 27.0, 1.0 / 54.0, 1.0 / 216.0);
        let weight = weights[steps];
        let held = 2.0 * weight * (4.5 * cu * cu - 1.5 * dot(u, u));
        value = held - f[leaving(level.cells, level.odd, cell, 26u - i)];
    } else {
        value = f[leaving(level.cells, level.odd, bound.w, i)];
    }
    let outside = neighbour(level.cells, cell, 26u - i);
    f[leaving(level.cells, level.odd, outside, i)] = value;
}
