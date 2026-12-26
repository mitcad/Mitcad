// SPDX-License-Identifier: MIT
// The heat the air carries over a face (heat.rs, limited and carried).

@group(0) @binding(0) var<uniform> heat: Heat;
@group(0) @binding(1) var<storage, read> t: array<f32>;
// The velocity, and the number of the cell's opening.
@group(0) @binding(2) var<storage, read> air: array<vec4<f32>>;

fn limited(here: f32, ahead: f32, behind: f32) -> f32 {
    let on = ahead - here;
    let back = here - behind;
    if (on * back <= 0.0) {
        return here;
    }
    let a = abs(back);
    let b = abs(on);
    let much = min(min(2.0 * a, (b + 2.0 * a) / 3.0), 2.0 * b);
    return here + 0.5 * much * sign(on);
}

fn carried(cell: u32, face: u32, behind_here: bool, behind_there: bool) -> f32 {
    let stride = over(heat.cells, face);
    let there = cell + stride;
    let along = 0.5 * (air[cell][face / 2u] + air[there][face / 2u]);
    let out = select(-along, along, (face & 1u) == 1u);
    var value = 0.5 * (t[cell] + t[there]);
    if (out > 0.0) {
        if (behind_here) {
            value = limited(t[cell], t[there], t[cell - stride]);
        }
    } else if (behind_there) {
        value = limited(t[there], t[cell], t[there + stride]);
    }
    return out * value;
}
