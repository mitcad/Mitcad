// SPDX-License-Identifier: MIT
// Adds the heat that leaves a finer box over its sides to the outer cells'
// registers, before its step (heat.rs, seam). Two words each: the lowest of the
// four fine cells, and the face.

@group(0) @binding(3) var<storage, read> pieces: array<vec2<u32>>;
@group(0) @binding(4) var<storage, read_write> seams: array<f32>;

@compute @workgroup_size(64)
fn main(@builtin(local_invocation_index) lid: u32,
        @builtin(workgroup_id) wid: vec3<u32>,
        @builtin(num_workgroups) groups: vec3<u32>) {
    let k = (wid.x + wid.y * groups.x) * 64u + lid;
    if (k >= heat.seams) {
        return;
    }
    let piece = pieces[k];
    let face = piece.y;
    let d = face / 2u;
    let a = over(heat.cells, 2u * ((d + 1u) % 3u) + 1u);
    let b = over(heat.cells, 2u * ((d + 2u) % 3u) + 1u);
    var sum = 0.0;
    for (var c = 0u; c < 4u; c++) {
        let cell = piece.x + a * (c & 1u) + b * (c >> 1u);
        sum += heat.alpha * (t[cell] - t[cell + over(heat.cells, face)])
            + carried(cell, face, true, true);
    }
    seams[k] += 0.125 * sum;
}
