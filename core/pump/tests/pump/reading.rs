// SPDX-License-Identifier: MIT
//! Impellers built from known numbers and read back (mitcad#6075): to 1 %
//! in lengths and 1° in angles, closer than the results need (1 % of the
//! outlet diameter changes the head by 2 %).

use mitcad_pump::{Body, Control, ImpellerReading, PumpError, SpinFrame, read_impeller};

use crate::support::Built;

fn read_about(bodies: &[Body], direction: [f64; 3]) -> Result<ImpellerReading, PumpError> {
    let frame = SpinFrame::new([0.0; 3], direction).expect("an axis");
    read_impeller(bodies, &frame, &Control::none())
}

fn read(built: &Built) -> ImpellerReading {
    read_about(&built.bodies(), [0.0, 0.0, 1.0]).expect("an impeller")
}

#[track_caller]
fn near(what: &str, got: f64, want: f64, tolerance: f64) {
    assert!(
        (got - want).abs() <= tolerance,
        "{what}: {got} instead of {want}"
    );
}

/// The numbers read against those built.
#[track_caller]
fn matches(built: &Built, reading: &ImpellerReading) {
    let i = &reading.impeller;
    assert_eq!(i.blades as usize, built.blades);
    near(
        "inlet diameter",
        i.inlet.diameter,
        built.inlet[0],
        0.01 * built.inlet[0],
    );
    near(
        "outlet diameter",
        i.outlet.diameter,
        built.outlet[0],
        0.01 * built.outlet[0],
    );
    near(
        "inlet width",
        i.inlet.width,
        built.inlet[1],
        0.01 * built.inlet[1],
    );
    near(
        "outlet width",
        i.outlet.width,
        built.outlet[1],
        0.01 * built.outlet[1],
    );
    near(
        "inlet angle",
        i.inlet.angle.to_degrees(),
        built.inlet[2],
        1.0,
    );
    near(
        "outlet angle",
        i.outlet.angle.to_degrees(),
        built.outlet[2],
        1.0,
    );
    near(
        "inlet thickness",
        i.inlet.thickness,
        built.thickness,
        0.03 * built.thickness,
    );
    near(
        "outlet thickness",
        i.outlet.thickness,
        built.thickness,
        0.03 * built.thickness,
    );
    assert_eq!(reading.closed, !built.open);
    // The blades lean back: growing angles mean it turns the other way,
    // clockwise seen from the suction side at +Z.
    assert_eq!(reading.clockwise, Some(built.hand > 0.0));
}

#[test]
fn a_closed_impeller_is_read_back() {
    let built = Built::new(5, [62.0, 16.0, 25.0], [213.0, 7.5, 30.0], 5.0);
    let reading = read(&built);
    matches(&built, &reading);
    near(
        "suction opening",
        reading.impeller.eye_diameter,
        built.eye,
        0.3,
    );
    near(
        "ring",
        reading.ring_diameter.expect("a shroud"),
        built.eye + 12.0,
        1.0,
    );
    assert_eq!(reading.suction, [0.0, 0.0, 1.0]);
    // A blade of 25° to 30° over 75.5 mm of radius: ∫ dr / sin β.
    near(
        "blade length",
        reading.impeller.blade_length.expect("read"),
        164.0,
        5.0,
    );
    // The directions at a blade's ends: outward, and around with the
    // rotation.
    for end in [reading.inlet_end, reading.outlet_end] {
        let [x, y, _] = end.at;
        let r = x.hypot(y);
        near(
            "outward",
            (end.along[0] * x + end.along[1] * y) / r,
            1.0,
            0.01,
        );
        near(
            "around",
            (end.around[1] * x - end.around[0] * y) / r,
            -1.0,
            1e-6,
        );
    }
}

#[test]
fn three_and_nine_blades_are_read_back() {
    let three = Built::new(3, [50.0, 18.0, 22.0], [160.0, 10.0, 22.0], 3.0);
    matches(&three, &read(&three));
    let mut nine = Built::new(9, [70.0, 15.0, 30.0], [140.0, 9.0, 45.0], 2.0);
    nine.open = true;
    nine.hand = -1.0;
    matches(&nine, &read(&nine));
}

#[test]
fn a_slanted_inlet_edge_gives_its_middle() {
    let mut built = Built::new(6, [80.0, 20.0, 24.0], [172.0, 14.0, 30.0], 4.0);
    built.slant = 8.0;
    let reading = read(&built);
    matches(&built, &reading);
    // From 72 to 88 mm over the height; read between a tenth and nine
    // tenths of it.
    near("least", reading.inlet_edge[0], 73.6, 1.5);
    near("largest", reading.inlet_edge[1], 86.4, 1.5);
}

#[test]
fn an_impeller_upside_down_about_a_reversed_axis_is_the_same() {
    let mut built = Built::new(6, [80.0, 20.0, 24.0], [172.0, 14.0, 30.0], 4.0);
    // The blades begin outside the suction opening here: at their inner ends
    // the channel has a wall on both sides, whichever way the axis points.
    built.eye = 66.0;
    let mut bodies = built.bodies();
    // Half a turn about X: the suction side at −Z.
    for body in &mut bodies {
        for p in &mut body.points {
            *p = [p[0], -p[1], -p[2]];
        }
    }
    for direction in [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]] {
        let reading = read_about(&bodies, direction).expect("an impeller");
        matches(&built, &reading);
        near("suction", reading.suction[2], -1.0, 1e-12);
        near("suction opening", reading.impeller.eye_diameter, 66.0, 0.3);
    }
}

#[test]
fn what_is_no_plain_impeller_is_refused_in_words() {
    let plain = Built::new(6, [80.0, 20.0, 24.0], [172.0, 14.0, 30.0], 4.0);
    let refused = |built: &Built| {
        read_about(&built.bodies(), [0.0, 0.0, 1.0])
            .expect_err("refused")
            .to_string()
    };
    let unlike = "the blades are not alike or not evenly spaced around the axis";
    assert_eq!(refused(&Built { odd: 0.15, ..plain }), unlike);
    let splitters = refused(&Built {
        splitters: true,
        ..plain
    });
    assert!(
        splitters.starts_with("the blades are not alike"),
        "{splitters}"
    );
    // A plate alone.
    let bodies = plain.bodies();
    assert_eq!(
        read_about(&bodies[..1], [0.0, 0.0, 1.0])
            .expect_err("no blades")
            .to_string(),
        "no blades were found around the axis"
    );
    // The blades alone.
    assert!(
        read_about(&bodies[2..], [0.0, 0.0, 1.0])
            .expect_err("no plate")
            .to_string()
            .starts_with("the blades stand on no plate")
    );
}

/// The blade's angle changes evenly over the radius, from 24° in the middle
/// of its rounded nose, half a thickness `h` from the inlet edge. The angle
/// is read at the edge, where the inlet's diameter is: there the same law
/// gives `24 − (outlet − 24) h / (46 − h)`, 46 mm being the radius the blade
/// spans. The cubic is fitted from 1.3 thicknesses inward, past
/// the nose, and followed out to the edge. On a blade that turns by 66° the
/// angle's curve is no cubic any more: fitted to the exact middle line it
/// comes out 0.7° too steep there at 1.5 mm and 1.6° at 4 mm, where the
/// middle of a circle's cut through a thick bent blade takes 0.4° back: 0.8°
/// and 1.2° in a program apart, on exact circles. The other 0.4° are for the
/// triangles. The parabola read before (mitcad#6634) is 2.1° and 3.3° off
/// there, and 0.7° and 1.05° on the blade that ends at 60°.
#[test]
fn blades_that_end_steep_or_radial_keep_their_inlet_angle() {
    for (outlet, within) in [(40.0, 0.4), (60.0, 0.4), (90.0, 1.6)] {
        for thickness in [1.5, 4.0] {
            let built = Built::new(6, [80.0, 20.0, 24.0], [172.0, 14.0, outlet], thickness);
            let reading = read(&built);
            let inlet = reading.impeller.inlet.angle.to_degrees();
            let half = 0.5 * thickness;
            let edge = 24.0 - (outlet - 24.0) * half / (46.0 - half);
            println!("to {outlet}°, {thickness} mm: {inlet:.2}° for {edge:.2}°");
            near("inlet angle", inlet, edge, within);
        }
    }
}

#[test]
fn blades_bent_forward_at_the_outlet_are_told() {
    let built = Built::new(6, [80.0, 20.0, 30.0], [172.0, 14.0, 120.0], 3.0);
    let reading = read(&built);
    // The angle at the end of a blade that turns by 90° is read to a few
    // degrees; that it leans forward is what counts.
    near(
        "outlet angle",
        reading.impeller.outlet.angle.to_degrees(),
        120.0,
        5.0,
    );
    assert!(matches!(
        reading.impeller.scaled(1e-3).check(),
        Err(PumpError::ForwardBlades(_))
    ));
}
