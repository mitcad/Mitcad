// SPDX-License-Identifier: MIT
//! The angles of piping components (`piping.rs`).

use mitcad_model::internal::build::frame;
use mitcad_model_build::base_angle;
use mitcad_model_build::internal::turned;

#[test]
fn zero_degrees_is_up_on_a_level_line_and_along_x_on_an_upright_one() {
    let origin = [1.0, 2.0, 3.0];
    let base = |x: [f64; 3], z: [f64; 3]| base_angle(&frame(origin, x, z)).to_degrees();
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    near(base([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]), 0.0);
    near(base([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]), -90.0);
    near(base([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]), 0.0);
    // (Along X its y axis is z times x, -Y; from x = Y up is a quarter on.)
    near(base([0.0, 1.0, 0.0], [1.0, 0.0, 0.0]), 90.0);
    near(base([0.0, -1.0, 0.0], [1.0, 0.0, 0.0]), -90.0);
    // A line along no axis has no such place: the target's own x.
    let slant = std::f64::consts::FRAC_1_SQRT_2;
    near(base([0.0, 1.0, 0.0], [slant, 0.0, slant]), 0.0);
}

#[test]
fn angles_are_shown_within_half_a_turn() {
    for (angle, shown) in [
        (270.0, -90.0),
        (-200.0, 160.0),
        (180.0, 180.0),
        (720.0, 0.0),
    ] {
        let got = turned(f64::to_radians(angle)).to_degrees();
        assert!((got - shown).abs() < 1e-9, "{angle}: {got}");
    }
}
