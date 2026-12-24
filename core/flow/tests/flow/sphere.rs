// SPDX-License-Identifier: MIT
//! A sphere in open air, solved as a study is: Johnson and Patel, "Flow
//! past a sphere up to a Reynolds number of 300", J. Fluid Mech. 378 (1999)
//! 19-70: drag 1.08 at a Reynolds number of 100, the air behind it turning
//! back over 0.88 diameters.

use mitcad_flow::{Compute, Control, Ended, When, solve_with};

use crate::common::{SHORT, off, sphere, wind};

#[test]
fn a_sphere_has_the_published_drag_and_wake() {
    let d = 100.0;
    let centre = [30.0, -20.0, 10.0];
    let problem = wind(sphere(d, centre), d, 100.0, 24.0);
    let results = solve_with(&problem, &Control::none(), &SHORT, Compute::Cpu).expect("a flow");
    let [drag, side, lift] = results.summary.force;
    // Where the air behind the sphere stops coming back.
    let wake = (0..300)
        .map(|k| 0.01 * f64::from(k))
        .find(|x| {
            let p = [centre[0] + d * (0.55 + x), centre[1], centre[2]];
            results
                .at(p, When::Mean)
                .is_some_and(|at| at.velocity[0] > 0.0)
        })
        .map(|x| x + 0.05)
        .expect("a wake's end");
    println!(
        "Re 100, 24 cells: drag {drag:.4} ({:+.1} %), side {side:.4}, lift {lift:.4}, wake {wake:.2}",
        100.0 * (drag / 1.08 - 1.0)
    );
    assert!(off(drag, 1.08) < 0.08, "{drag}");
    assert!(side.abs() < 0.02 && lift.abs() < 0.02);
    assert!(off(wake, 0.88) < 0.2, "{wake}");
    assert_eq!(results.ended, Ended::Settled);
    assert_eq!(results.summary.shedding, None);
    // The numbers around it.
    let numbers = &results.numbers;
    assert!(off(numbers.frontal_area, 0.25 * std::f64::consts::PI * d * d) < 0.005);
    assert!(off(numbers.reynolds, 100.0) < 0.002);
    assert!(numbers.checked);
    assert!(
        off(
            results.force()[0],
            drag * 60.0 * numbers.frontal_area * 1e-6
        ) < 1e-9
    );
    // The pressure in front is the moving air's (a little more in a sticky
    // flow), and falls behind the sphere's sides.
    let (points, pressure) = results.surface_flow(When::Mean);
    let near = |at: [f64; 3]| {
        let k = (0..points.len())
            .min_by(|a, b| {
                let away = |k: &usize| mitcad_vec3::distance(points[*k], at);
                away(a).total_cmp(&away(b))
            })
            .expect("points");
        pressure[k].expect("air beside it").pressure
    };
    let front = near([centre[0] - 0.5 * d, centre[1], centre[2]]);
    let above = near([centre[0], centre[1], centre[2] + 0.5 * d]);
    assert!((0.9..1.3).contains(&front), "{front}");
    assert!(above < 0.0, "{above}");
}
