// SPDX-License-Identifier: MIT
//! A part that turns on a pin: an open steel ring (hole 10 mm, outside
//! 30 mm, 2 mm thick) held radially at its hole and turned by 5° at one
//! outer edge. It turns as a rigid body, so no place of it is stressed and
//! nothing holds it back. With the hole's nodes kept on their first
//! tangents the hole would have to grow by `1 / cos 5° − 1`, which takes
//! more than 1000 MPa.

use crate::common::{GLOBAL, direct, node_at, problem, support};
use crate::support::tube;

use mitcad_fea::{
    Axis, Control, NonlinearSettings, Selection, Support, SupportKind, solve_nonlinear,
};

const INNER: f64 = 5.0;
const OUTER: f64 = 15.0;
/// The outer edge at angle 0, along the axis.
const EDGE: u32 = 19;

#[test]
fn a_part_turns_on_its_pin_without_stress() {
    let sweep = 1.5 * std::f64::consts::PI;
    let mut setup = problem(tube(INNER, OUTER, sweep, 2.0, [2, 9, 1]), "Lever");
    let turn = 5f64.to_radians();
    setup.supports = vec![
        support(
            "Pin",
            &[0],
            SupportKind::Pin {
                axis: Axis {
                    origin: [0.0; 3],
                    direction: [0.0, 0.0, 2.0],
                },
                radial: true,
                tangential: false,
                axial: true,
            },
        ),
        Support {
            name: "Push".to_string(),
            selection: Selection {
                edges: vec![EDGE],
                ..Selection::default()
            },
            kind: SupportKind::Displacement {
                axes: GLOBAL,
                values: [None, Some(OUTER * turn.sin()), None],
            },
        },
    ];
    let settings = NonlinearSettings {
        steps: 2,
        ..NonlinearSettings::default()
    };
    let solution =
        solve_nonlinear(&setup, &[], &settings, &direct(), &Control::none()).expect("solves");
    let stopped = &solution.summary.stopped;
    assert!(stopped.is_none(), "{stopped:?}");
    let last = solution.steps.cases.last().expect("a step");
    let largest = last
        .stress
        .iter()
        .flatten()
        .map(|s| s.von_mises())
        .fold(0.0, f64::max);
    assert!(largest < 1e-3, "{largest} MPa in a part that only turns");
    for reaction in &last.reactions {
        assert!(
            reaction.force.iter().all(|f| f.abs() < 1e-3),
            "{reaction:?}"
        );
    }
    // The far end of the ring has turned as much.
    let far = node_at(&setup.mesh, [0.0, -OUTER, 1.0]);
    let (sin, cos) = turn.sin_cos();
    let expected = [OUTER * sin, OUTER * (1.0 - cos), 0.0];
    for (value, right) in last.displacement[far].iter().zip(expected) {
        assert!(
            (value - right).abs() < 1e-6,
            "{:?}, right {expected:?}",
            last.displacement[far]
        );
    }
}
