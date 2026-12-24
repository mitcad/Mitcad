// SPDX-License-Identifier: MIT
// Adds a box's partial forces to the step's, and after the last box puts
// the step's in the samples: the first vector counts them (its x) and the
// next two hold the running sums.

@group(0) @binding(0) var<uniform> level: Level;
@group(0) @binding(1) var<storage, read> partials: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> samples: array<vec4<f32>>;

@compute @workgroup_size(1)
fn main() {
    var force = vec4<f32>(0.0);
    var torque = vec4<f32>(0.0);
    let groups = (level.walls + 63u) / 64u;
    for (var g = 0u; g < groups; g++) {
        force += partials[2u * g];
        torque += partials[2u * g + 1u];
    }
    samples[1] += level.force_scale * force;
    samples[2] += level.torque_scale * torque;
    if (level.last == 1u) {
        let slot = 3u + 2u * u32(samples[0].x);
        if (slot + 1u < arrayLength(&samples)) {
            samples[slot] = samples[1];
            samples[slot + 1u] = samples[2];
        }
        samples[0].x += 1.0;
        samples[1] = vec4<f32>(0.0);
        samples[2] = vec4<f32>(0.0);
    }
}
