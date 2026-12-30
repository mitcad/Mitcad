// SPDX-License-Identifier: MIT
// The boundary elements' product with a vector (mitcad#7998): the sum over
// some sources of the kernel at their centroids, for some rows, added to
// what the rows have. The formulas and the sine and cosine are those of
// core/acoustics/src/radiation/lanes.rs.

struct Tile {
    first_row: u32,
    end_row: u32,
    first_source: u32,
    end_source: u32,
    // The elements: source s is an image of element s % count.
    count: u32,
    // 0: what stands before the pressure, 1: before the speed.
    side: u32,
    k: f32,
    beta: f32,
}

@group(0) @binding(0) var<uniform> tile: Tile;
// Two of each source: the place with its weight, and the normal. The first
// ones are the elements themselves.
@group(0) @binding(1) var<storage, read> sources: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read> x: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read_write> y: array<vec2<f32>>;

const PI: f32 = 3.14159265358979;

// The cosine and the sine of so many turns, from half the angle of what is
// left of whole turns. The language holds its own only to 2^-11, between -pi
// and pi alone, and lets a compiler reorder a sum, but rounds exactly (WGSL,
// 15.7.4 and 15.7.5): so round() here, not the sum the CPU's lanes round by.
fn circle(turns: f32) -> vec2<f32> {
    let left = turns - round(turns);
    let a = left * PI;
    let s = a * a;
    let sine = a * (1.0 + s * (-1.0 / 6.0 + s * (1.0 / 120.0 + s * (-1.0 / 5040.0
        + s * (1.0 / 362880.0 - s * (1.0 / 39916800.0))))));
    let cosine = 1.0 + s * (-0.5 + s * (1.0 / 24.0 + s * (-1.0 / 720.0
        + s * (1.0 / 40320.0 + s * (-1.0 / 3628800.0 + s * (1.0 / 479001600.0))))));
    return vec2<f32>(1.0 - 2.0 * sine * sine, 2.0 * sine * cosine);
}

@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let row = tile.first_row + id.x;
    if (row >= tile.end_row) {
        return;
    }
    let place = sources[2u * row].xyz;
    let nx = sources[2u * row + 1u].xyz;
    let k = tile.k;
    let beta = tile.beta;
    var sum = vec2<f32>(0.0, 0.0);
    for (var s = tile.first_source; s < tile.end_source; s = s + 1u) {
        let source = sources[2u * s];
        let ny = sources[2u * s + 1u].xyz;
        let apart = place - source.xyz;
        let square = dot(apart, apart);
        if (square <= 0.0) {
            continue;
        }
        let r = sqrt(square);
        let inverse = 1.0 / r;
        let wave = circle(k * r * (0.5 / PI));
        let of_x = dot(apart, nx) * inverse;
        var f: vec2<f32>;
        if (tile.side == 0u) {
            let of_y = -dot(apart, ny) * inverse;
            let facing = dot(nx, ny);
            let both = of_x * of_y;
            let near = inverse * inverse;
            let real = (3.0 * near - k * k) * both + near * facing;
            let imaginary = k * inverse * (3.0 * both + facing);
            f = vec2<f32>(beta * imaginary - inverse * of_y, -beta * real - k * of_y);
        } else {
            f = vec2<f32>(1.0 - beta * k * of_x, beta * inverse * of_x);
        }
        // Times e^(-jkr) / (4 pi r), the weight and the vector.
        let size = inverse * (0.25 / PI) * source.w;
        let g = size * vec2<f32>(f.x * wave.x + f.y * wave.y, f.y * wave.x - f.x * wave.y);
        let v = x[s % tile.count];
        sum = sum + vec2<f32>(g.x * v.x - g.y * v.y, g.x * v.y + g.y * v.x);
    }
    y[row] = y[row] + sum;
}
