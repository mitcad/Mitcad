// SPDX-License-Identifier: MIT
// One step of a box's temperatures (heat.rs, next).

@group(0) @binding(3) var<storage, read> kinds: array<u32>;
@group(0) @binding(4) var<storage, read> records: array<u32>;
@group(0) @binding(5) var<storage, read_write> after: array<f32>;
// The heat out of the finer box inside since the last step.
@group(0) @binding(6) var<storage, read_write> seams: array<f32>;
@group(0) @binding(7) var<storage, read_write> sums: array<f32>;

fn word(at: u32) -> f32 {
    return bitcast<f32>(records[at]);
}

fn next_of(cell: u32) -> f32 {
    let here = t[cell];
    let kind = kinds[cell];
    if (kind < AIR) {
        return here;
    }
    if (kind == AIR) {
        var gained = 0.0;
        for (var face = 0u; face < 6u; face++) {
            gained += heat.alpha * (t[cell + over(heat.cells, face)] - here)
                - carried(cell, face, true, true);
        }
        return here + gained;
    }
    let own = (kind - OWN) * CELL_WORDS;
    let bits = records[own + 1u];
    if ((bits & HELD) != 0u) {
        return here;
    }
    var gained = word(own + 10u);
    for (var face = 0u; face < 6u; face++) {
        if (((bits >> (SEAM + face)) & 1u) == 1u) {
            // One cell reads each, so it can empty it.
            let seam = records[own + 3u];
            gained += seams[seam];
            seams[seam] = 0.0;
            continue;
        }
        gained += word(own + 4u + face) * (t[cell + over(heat.cells, face)] - here);
        if (((bits >> (FLOWS + face)) & 1u) == 1u) {
            gained -= carried(cell, face,
                ((bits >> (FLOWS + (face ^ 1u))) & 1u) == 1u,
                ((bits >> (BEHIND + face)) & 1u) == 1u);
        }
    }
    let sent = radiated(word(own + 11u), here, heat.ambient);
    return here + (gained - sent.x) / (word(own + 12u) + sent.y);
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (any(id >= heat.cells)) {
        return;
    }
    let cell = id.x + heat.cells.x * (id.y + heat.cells.y * id.z);
    let value = next_of(cell);
    after[cell] = value;
    if (heat.average == 1u) {
        sums[cell] += value;
    }
}
