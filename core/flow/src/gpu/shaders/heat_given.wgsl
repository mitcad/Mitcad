// SPDX-License-Identifier: MIT
// What each of the bodies' cells gives in a step (heat.rs, exchanged): to the
// air, to the surroundings, to another body; and its temperature.

@group(0) @binding(0) var<uniform> heat: Heat;
@group(0) @binding(1) var<storage, read> records: array<u32>;
@group(0) @binding(2) var<storage, read> t: array<f32>;
@group(0) @binding(3) var<storage, read_write> given: array<vec4<f32>>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let k = (wid.x + wid.y * groups.x) * 64u + lid;
    if (k >= heat.solids) {
        return;
    }
    let own = k * CELL_WORDS;
    let cell = records[own];
    let bits = records[own + 1u];
    let here = t[cell];
    var to_air = 0.0;
    var to_body = 0.0;
    for (var face = 0u; face < 6u; face++) {
        let heat_out = bitcast<f32>(records[own + 4u + face])
            * (here - t[cell + over(heat.cells, face)]);
        if (((bits >> (AIRY + face)) & 1u) == 1u) {
            to_air += heat_out;
        } else if (((bits >> (TOUCH + face)) & 1u) == 1u) {
            to_body += heat_out;
        }
    }
    let sent = radiated(bitcast<f32>(records[own + 11u]), here, heat.ambient);
    given[k] = vec4<f32>(to_air, sent.x, to_body, here);
}
