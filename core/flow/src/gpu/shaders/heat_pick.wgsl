// SPDX-License-Identifier: MIT
// The air in the openings' cells, for the fans' and vents' flows.

@group(0) @binding(0) var<storage, read> places: array<u32>;
@group(0) @binding(1) var<storage, read> air: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> picked: array<vec4<f32>>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let k = (wid.x + wid.y * groups.x) * 64u + lid;
    // The list is filled up to four words when it is shorter: those pick the
    // first place, which no one reads.
    if (k < arrayLength(&places) && k < arrayLength(&picked)) {
        picked[k] = air[places[k]];
    }
}
