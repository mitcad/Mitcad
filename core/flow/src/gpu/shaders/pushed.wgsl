// SPDX-License-Identifier: MIT
// What pushes a cell's air (mitcad#6431; collide.rs, collide_pushed): warm
// air's lift, a fan, and the resistance of a vent.

struct Lift {
    // Of a kelvin, in cells per step squared.
    lift: vec4<f32>,
    // By opening: its push, and its resistance.
    openings: array<vec4<f32>, 16>,
}

@group(0) @binding(6) var<storage, read> t: array<f32>;
// The velocity, and the number of the cell's opening.
@group(0) @binding(7) var<storage, read_write> air: array<vec4<f32>>;
@group(0) @binding(8) var<uniform> lifting: Lift;

// The velocity halfway through the step.
fn halfway(cell: u32, before: vec3<f32>) -> vec3<f32> {
    var along = lifting.lift.xyz * t[cell];
    var resistance = 0.0;
    let opening = u32(air[cell].w);
    if (opening > 0u) {
        let pushed = lifting.openings[opening - 1u];
        along += pushed.xyz;
        resistance = pushed.w;
    }
    let speeds = before + 0.5 * along;
    if (resistance > 0.0) {
        return speeds / (0.5 + sqrt(0.25 + 0.5 * resistance * length(speeds)));
    }
    return speeds;
}
