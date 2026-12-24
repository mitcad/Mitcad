// SPDX-License-Identifier: MIT
// The uniform of every kernel of the GPU backend (mitcad#3282): sizes, a
// mode and four coefficients; the helpers the kernels share. Put before
// each kernel's own source.

struct Params {
    n: u32,
    m: u32,
    k: u32,
    mode: u32,
    c0: f32,
    c1: f32,
    c2: f32,
    c3: f32,
}
@group(0) @binding(0) var<uniform> params: Params;

// The element of an invocation of a dispatch over one or two dimensions of
// 256-invocation workgroups.
fn element_index(lid: u32, wid: vec3<u32>, groups: vec3<u32>) -> u32 {
    return (wid.x + wid.y * groups.x) * 256u + lid;
}

// Whether a value is finite, read from its bits (WGSL may assume floats
// are finite in comparisons).
fn finite(v: f32) -> bool {
    return (bitcast<u32>(v) & 0x7f800000u) != 0x7f800000u;
}
