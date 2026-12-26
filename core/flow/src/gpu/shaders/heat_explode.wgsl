// SPDX-License-Identifier: MIT
// Hands the outer cells' air to the finer box's ghost cells along the outer
// cells' slopes (heat_cpu.rs, explode); the list is explode.wgsl's.

struct Sizes {
    outer: vec4<u32>,
}

@group(0) @binding(0) var<uniform> sizes: Sizes;
@group(0) @binding(1) var<storage, read> outer_t: array<f32>;
@group(0) @binding(2) var<storage, read> outer_air: array<vec4<f32>>;
@group(0) @binding(3) var<storage, read> ghosts: array<u32>;
@group(0) @binding(4) var<storage, read_write> t: array<f32>;
@group(0) @binding(5) var<storage, read_write> air: array<vec4<f32>>;

fn at(place: u32) -> vec4<f32> {
    return vec4<f32>(outer_air[place].xyz, outer_t[place]);
}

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
    var strides = vec3<u32>(1u, sizes.outer.x, sizes.outer.x * sizes.outer.y);
    var value = at(place);
    for (var d = 0u; d < 3u; d++) {
        let lower = (bits >> (3u + d)) & 1u;
        let upper = (bits >> (6u + d)) & 1u;
        if (lower + upper > 0u) {
            let side = select(-0.25, 0.25, ((bits >> d) & 1u) == 1u);
            value += side / f32(lower + upper)
                * (at(place + upper * strides[d]) - at(place - lower * strides[d]));
        }
    }
    t[ghost] = value.w;
    air[ghost] = vec4<f32>(value.xyz, air[ghost].w);
}
