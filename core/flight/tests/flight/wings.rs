// SPDX-License-Identifier: MIT
//! The strips: the lifting line's closed solutions, the lag at a high
//! speed, and the loads past stall.

use std::f64::consts::PI;

use mitcad_flight::air::{AirModel, Controls, Flow};
use mitcad_flight::{FlightError, Influence, StripModel};

use crate::support::{AIR, DENSITY, TestSection, Wing, model, near};

fn flow(speed: f64, degrees: f64) -> Flow {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Flow {
        velocity: [speed * cos, 0.0, speed * sin],
        turn: [0.0; 3],
        down: [0.0, 0.0, 1.0],
        density: DENSITY,
        viscosity: AIR.viscosity,
    }
}

fn wing(wing: &Wing) -> StripModel {
    model(wing.strips(), vec![TestSection::default()], true)
}

/// Lift and drag coefficients as the memory is.
fn coefficients(air: &StripModel, flow: &Flow) -> (f64, f64) {
    let force = air.load(flow, &Controls::default()).force;
    let [u, _, w] = flow.velocity;
    let square = u * u + w * w;
    let area: f64 = air.strips().iter().map(|s| s.chord * s.width).sum();
    let scale = 0.5 * DENSITY * square * area * square.sqrt();
    (
        (force[0] * w - force[2] * u) / scale,
        -(force[0] * u + force[2] * w) / scale,
    )
}

fn lift_slope(of: &Wing, degrees: f64) -> f64 {
    let mut air = wing(of);
    let flow = flow(10.0, degrees);
    assert!(air.settle(&flow, &Controls::default()));
    coefficients(&air, &flow).0 / degrees.to_radians()
}

/// Prandtl's lifting line: an elliptic wing's lift slope is `2π / (1 + 2 /
/// A)`, a rectangular one of aspect ratio 6 has 4.530 per radian (Glauert's
/// series with a section slope of 2π).
#[test]
fn wings_have_the_lifting_lines_slope() {
    // Aspect ratio 8/π · span / (2 · chord).
    for ratio in [6.0, 10.0] {
        let elliptic = Wing {
            span: ratio * 0.2 * PI / 4.0,
            chord: |s| 0.2 * (1.0 - s * s).max(0.0).sqrt(),
            strips: 40,
            ..Wing::default()
        };
        let closed = 2.0 * PI / (1.0 + 2.0 / ratio);
        near(lift_slope(&elliptic, 4.0) / closed, 1.0, 0.01, "elliptic");
    }
    for (strips, within) in [(20, 0.02), (40, 0.01), (80, 0.005)] {
        let rectangular = Wing {
            span: 1.2,
            chord: |_| 0.2,
            strips,
            ..Wing::default()
        };
        let slope = lift_slope(&rectangular, 4.0);
        near(slope / 4.530, 1.0, within, "rectangular");
    }
}

/// The lag ends at the settled downwash whatever the speed and the number
/// of strips: the step of a dive is far longer than the lag of a strip.
#[test]
fn the_lag_comes_to_rest_at_any_speed() {
    let none = Controls::default();
    let many = Wing {
        strips: 80,
        ..Wing::default()
    };
    for speed in [10.0, 80.0] {
        let (mut late, mut rest) = (wing(&many), wing(&many));
        late.settle(&flow(speed, 1.5), &none);
        let now = flow(speed, 4.0);
        rest.settle(&now, &none);
        for _ in 0..240 {
            late.follow(&now, &none, 1.0 / 480.0);
        }
        for (a, b) in late.circulation().iter().zip(rest.circulation()) {
            assert!((a / b - 1.0).abs() < 1e-9, "{a} {b} at {speed} m/s");
        }
    }
}

/// Past stall the loads along the wing are not saw-toothed and stand still,
/// at 20, 40 and 80 strips. (Without the smoothing the same wing has up to
/// 47 turns along its span and its lift swings by more than a tenth.)
#[test]
fn a_stalled_wing_has_no_saw_tooth() {
    let none = Controls::default();
    for strips in [20, 40, 80] {
        for degrees in [14.0, 17.0, 20.0] {
            let mut air = wing(&Wing {
                strips,
                ..Wing::default()
            });
            air.settle(&flow(10.0, 5.0), &none);
            let now = flow(10.0, degrees);
            let (mut least, mut most) = (f64::INFINITY, 0.0_f64);
            for k in 0..720 {
                air.follow(&now, &none, 1.0 / 480.0);
                if k >= 660 {
                    let lift = coefficients(&air, &now).0;
                    least = least.min(lift);
                    most = most.max(lift);
                }
            }
            assert!(
                most - least < 0.01 * most,
                "{strips} {degrees}: the lift swings"
            );
            let steps: Vec<f64> = air.circulation().windows(2).map(|w| w[1] - w[0]).collect();
            let turns = steps.windows(2).filter(|w| w[0] * w[1] < 0.0).count();
            assert!(turns <= 8, "{strips} {degrees}: {turns} turns");
            assert!((0.6..1.3).contains(&most), "{strips} {degrees}: {most}");
        }
    }
}

/// A roll is held back by the wing that flies and driven on by the one that
/// stalls: autorotation, how a wing drops.
#[test]
fn a_roll_is_damped_before_stall_and_driven_past_it() {
    let none = Controls::default();
    for strips in [20, 40, 80] {
        let of = Wing {
            strips,
            ..Wing::default()
        };
        let rolling = |degrees: f64| {
            let (sin, cos) = f64::to_radians(degrees).sin_cos();
            let about = |rate: f64| {
                let mut air = wing(&of);
                let mut now = flow(10.0, degrees);
                air.settle(&now, &none);
                now.turn = [rate * cos, 0.0, rate * sin];
                for _ in 0..240 {
                    air.follow(&now, &none, 1.0 / 480.0);
                }
                let moment = air.load(&now, &none).moment;
                moment[0] * cos + moment[2] * sin
            };
            // Per half a span's way over the speed.
            let unit = 0.5 * DENSITY * 100.0 * 0.256 * 1.6;
            (about(0.3) - about(-0.3)) / 0.6 / unit * (2.0 * 10.0 / 1.6)
        };
        assert!(rolling(4.0) < -0.4, "{strips}");
        assert!(rolling(18.0) > 0.3, "{strips}");
    }
}

/// Backwards, sideways and standing still the strips give numbers.
#[test]
fn every_attitude_has_a_load() {
    let mut air = wing(&Wing::default());
    for velocity in [
        [-10.0, 0.0, 0.0],
        [0.0, 10.0, 0.0],
        [0.0, 0.0, 10.0],
        [0.0, 0.0, -10.0],
        [0.0; 3],
    ] {
        let now = Flow {
            velocity,
            ..flow(1.0, 0.0)
        };
        for _ in 0..10 {
            air.follow(&now, &Controls::default(), 1.0 / 480.0);
        }
        let load = air.load(&now, &Controls::default());
        assert!(load.force.iter().chain(&load.moment).all(|v| v.is_finite()));
    }
}

#[test]
fn strips_that_do_not_fit_are_refused() {
    let refused = |strips, velocity| {
        let influence = Influence {
            velocity,
            beside: Vec::new(),
        };
        let section = Box::new(TestSection::default());
        match StripModel::new(strips, vec![section], influence, Vec::new()) {
            Err(FlightError::Air(text)) => text,
            _ => panic!("not refused"),
        }
    };
    assert_eq!(refused(Vec::new(), Vec::new()), "the aircraft has no wing");
    let strips = Wing::default().strips();
    assert!(refused(strips.clone(), vec![[0.0; 3]; 3]).contains("influence"));
    let mut flat = strips.clone();
    flat[3].chord = 0.0;
    assert!(refused(flat, Vec::new()).contains("no size"));
    let mut mixed = strips;
    mixed[3].surface = 7;
    assert!(refused(mixed, Vec::new()).contains("follow each other"));
}
