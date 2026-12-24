// SPDX-License-Identifier: MIT
//! The solved aircraft at other angles, speeds and deflections: held to the
//! stored results, which a solve of its own gave each.

use std::sync::OnceLock;

use mitcad_aero::aircraft::GRAVITY;
use mitcad_aero::results::AeroResults;
use mitcad_aero::{AeroError, AirForces, Condition, Control, Live};

use crate::aircraft::{fuselage, glider};
use crate::common::model;

/// The glider solved at 8 m/s, once for all tests here.
fn solved() -> &'static (AeroResults, Live) {
    static SOLVED: OnceLock<(AeroResults, Live)> = OnceLock::new();
    SOLVED.get_or_init(|| {
        let none = Control::none();
        let model = model(glider(0.075, Some(fuselage())));
        let results = model.results(Some(8.0), &none).expect("results");
        let live = Live::new(model, &results, &none).expect("a solved aircraft");
        (results, live)
    })
}

fn at(condition: &Condition) -> AirForces {
    solved()
        .1
        .at(condition, &Control::none())
        .expect("a condition")
}

fn near(found: f64, wanted: f64, within: f64, what: &str) {
    assert!((found - wanted).abs() < within, "{what}: {found} {wanted}");
}

/// At the solved condition it is the stored result: level flight, and every
/// strip's lift and stall margin.
#[test]
fn the_solved_condition_gives_the_stored_result() {
    let (results, live) = solved();
    let level = results.level.expect("a level flight");
    assert_eq!(live.solved().speed, results.speed);
    near(live.solved().angle, level.angle, 1e-12, "angle");
    near(
        live.solved().deflections[0],
        level.elevator,
        1e-12,
        "elevator",
    );
    let found = at(live.solved());
    let weight = 0.6 * GRAVITY;
    near(found.forces.lift / weight, 1.0, 1e-8, "lift");
    near(found.load_factor.expect("a mass"), 1.0, 1e-8, "load factor");
    near(found.forces.pitch / weight, 0.0, 1e-8, "pitch");
    near(found.forces.drag / level.drag, 1.0, 1e-8, "drag");
    near(found.lift_to_drag, level.lift_to_drag, 1e-7, "ratio");
    let stored = &results.in_flight;
    assert_eq!(found.strips.rows.len(), stored.rows.len());
    for (new, old) in found.strips.rows.iter().zip(&stored.rows) {
        near(new.lift, old.lift, 1e-8, "a strip's lift");
        near(new.lift_per_span, old.lift_per_span, 1e-7, "lift by span");
        near(new.used, old.used, 1e-8, "a strip's stall margin");
        near(new.angle, old.angle, 1e-6, "a strip's angle");
    }
}

/// Away from it, it is the curves by angle, which were solved one from
/// another: as long as no strip is stalled, where the solution is one.
#[test]
fn other_angles_give_the_curves() {
    let (results, live) = solved();
    let mut compared = 0;
    for row in &results.angles {
        let found = at(&Condition {
            angle: row.angle,
            deflections: vec![0.0; 3],
            ..live.solved().clone()
        });
        if found.stall_margin <= 0.0 {
            break;
        }
        compared += 1;
        let found = found.coefficients;
        near(found.lift, row.lift, 1e-7, "lift");
        near(found.drag, row.drag, 1e-7, "drag");
        near(found.induced_drag, row.induced_drag, 1e-7, "induced drag");
        near(found.pitch, row.moment, 1e-7, "moment");
    }
    assert!(compared > 8, "{compared}");
}

/// Sideslip and deflections against the stored derivatives and the control
/// surfaces' effects, with their signs.
#[test]
fn sideslip_and_deflections_give_the_stored_effects() {
    let (results, live) = solved();
    let slipping = |degrees: f64| {
        at(&Condition {
            sideslip: degrees,
            ..live.solved().clone()
        })
        .coefficients
    };
    // The derivatives are read over half a degree to both sides.
    let (right, left) = (slipping(0.5), slipping(-0.5));
    let over = 1.0_f64.to_radians();
    let d = results.derivatives;
    near(
        (right.side - left.side) / over,
        d.side_sideslip,
        1e-6,
        "side",
    );
    near(
        (right.roll - left.roll) / over,
        d.roll_sideslip,
        1e-6,
        "roll",
    );
    near((right.yaw - left.yaw) / over, d.yaw_sideslip, 1e-6, "yaw");
    for (k, effect) in results.control_effects.iter().enumerate() {
        let turned = |degrees: f64| {
            let mut condition = live.solved().clone();
            condition.deflections[k] += degrees;
            at(&condition).coefficients
        };
        let (more, less) = (turned(1.0), turned(-1.0));
        let name = &effect.name;
        near(0.5 * (more.lift - less.lift), effect.lift, 1e-7, name);
        near(0.5 * (more.roll - less.roll), effect.roll, 1e-7, name);
        near(0.5 * (more.pitch - less.pitch), effect.pitch, 1e-7, name);
        near(0.5 * (more.yaw - less.yaw), effect.yaw, 1e-7, name);
    }
    // A mirrored flight is the mirror image, far off the solved one too.
    let (right, left) = (slipping(12.0), slipping(-12.0));
    near(right.lift, left.lift, 1e-8, "lift");
    near(right.yaw, -left.yaw, 1e-8, "yaw");
    assert!(right.yaw > 0.0, "the nose turns into the wind");
}

/// Faster, the same angle lifts by the square of the speed but for the
/// Reynolds number's part; a pulled wing uses more of its highest lift.
#[test]
fn speed_and_angle_move_the_forces() {
    let (_, live) = solved();
    let slow = at(live.solved());
    let fast = at(&Condition {
        speed: 16.0,
        ..live.solved().clone()
    });
    near(fast.forces.lift / slow.forces.lift, 4.0, 0.1, "lift");
    assert!(fast.coefficients.profile_drag < slow.coefficients.profile_drag);
    let pulled = at(&Condition {
        angle: live.solved().angle + 5.0,
        ..live.solved().clone()
    });
    assert!(pulled.stall_margin < slow.stall_margin && pulled.stall_margin > 0.0);
    assert!(!slow.warnings.iter().any(|w| w.contains("past its stall")));
}

#[test]
fn what_the_method_does_not_hold_for_is_refused_in_words() {
    let (_, live) = solved();
    let refused = |change: &dyn Fn(&mut Condition)| {
        let mut condition = live.solved().clone();
        change(&mut condition);
        match live.at(&condition, &Control::none()) {
            Err(AeroError::Input(text)) => text,
            other => panic!("not refused: {:?}", other.map(|f| f.condition)),
        }
    };
    let [low, high] = live.range().angle;
    assert!(low < -2.0 && high > 9.0 && high < 30.0, "{low} {high}");
    assert!(refused(&|c| c.angle = high + 1.0).starts_with("the angle of attack must be from"));
    assert!(refused(&|c| c.angle = f64::NAN).starts_with("the angle of attack"));
    assert!(refused(&|c| c.sideslip = -20.0).starts_with("the sideslip must be from -15 to 15°"));
    assert!(refused(&|c| c.speed = 0.5).starts_with("the speed must be from"));
    assert!(refused(&|c| c.speed = 150.0).contains("the speed of sound"));
    assert_eq!(
        refused(&|c| c.deflections[2] = 30.0),
        "Rudder: its deflection must be from -25 to 25°"
    );
    assert!(refused(&|c| c.deflections.clear()).contains("needs a deflection"));
}
