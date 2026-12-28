// SPDX-License-Identifier: MIT
//! The force, the lift and the torque against flows with an exact solution,
//! a ground's effect among them, and where several bodies or a face on the
//! cells' middles put the walls (mitcad#6634).

use std::f64::consts::PI;
use std::sync::Arc;

use mitcad_flow::cpu::Cpu;
use mitcad_flow::cuts::cuts;
use mitcad_flow::lattice::{Q, direction};
use mitcad_flow::tank::{Cuts, Layout, Side, Start, Tank};
use mitcad_flow::{Backend, Sample, Tunnel};
use mitcad_vec3::Vec3;
use mitcad_voxel::VoxelGrid;

use crate::common::{Body, block, off, periodic, rod, single, sphere, wind};

/// The last sample after `steps` steps.
fn last(tank: &Tank, steps: usize) -> Sample {
    let mut samples = Vec::new();
    Cpu::new(tank, 1)
        .run(steps, false, &mut samples)
        .expect("steps");
    *samples.last().expect("a sample")
}

/// The force and torque a slice of a still bar feels in a box whose sides and
/// first state have the velocity `field`, and whose floor is `floor`.
fn slice(
    (diameter, middle): (f64, [f64; 2]),
    cells: [usize; 2],
    viscosity: f64,
    field: impl Fn(Vec3) -> [f64; 3] + Send + Sync + Copy + 'static,
    floor: Side,
    centre: Vec3,
    steps: usize,
) -> Sample {
    let body = rod(diameter, middle, -10.0, 10.0);
    let bodies = |grid: &VoxelGrid| cuts(grid, std::slice::from_ref(&body));
    let side = || Side::Wall(Arc::new(field));
    let tank = Tank::new(&Layout {
        centre,
        ..single(
            [cells[0], cells[1], 1],
            [
                [side(), side()],
                [floor, side()],
                [Side::Periodic, Side::Periodic],
            ],
            viscosity,
            &bodies,
            Start::By(Arc::new(move |p| (0.0, field(p)))),
        )
    })
    .expect("a tank");
    last(&tank, steps)
}

/// A very slow flow across a still bar at 30 degrees, in a fluid that also
/// turns about it. The first part is Lamb's (Hydrodynamics, art. 343): with
/// the velocity `c (ln(r/a) + ...)` the bar feels `4 pi mu c` along it, so a
/// drag and a lift of its cosine and sine. The second is the flow between two
/// round walls: `w (r - a²/r)` turns the bar by `4 pi mu w a²`. The exact
/// velocities stand on the box's sides. About another point the force adds its
/// arm's torque.
#[test]
fn a_bar_in_a_slow_flow_feels_the_exact_drag_lift_and_torque() {
    const N: usize = 48;
    let (radius, viscosity) = (8.0, 0.1);
    let (c, w) = (2e-4, 2e-5);
    let middle = [24.3, 23.8];
    let about = [20.0, 27.0, 0.5];
    let along = [(PI / 6.0).cos(), (PI / 6.0).sin()];
    let field = move |p: Vec3| {
        let (x, y) = (p[0] - middle[0], p[1] - middle[1]);
        let r2 = x * x + y * y;
        let near = radius * radius / r2;
        if near.is_nan() || near > 1.0 {
            return [0.0; 3];
        }
        let forward = c * (0.5 - 0.5 * near - 0.5 * near.ln());
        let outward = c * (near - 1.0) * (x * along[0] + y * along[1]) / r2;
        let turn = w * (1.0 - near);
        [
            forward * along[0] + outward * x - turn * y,
            forward * along[1] + outward * y + turn * x,
            0.0,
        ]
    };
    let found = slice(
        (2.0 * radius, middle),
        [N, N],
        viscosity,
        field,
        Side::Wall(Arc::new(field)),
        about,
        1800,
    );
    let force = along.map(|e| 4.0 * PI * viscosity * c * e);
    let torque = 4.0 * PI * viscosity * w * radius * radius + (middle[0] - about[0]) * force[1]
        - (middle[1] - about[1]) * force[0];
    println!("{found:?} for {force:?}, {torque}");
    // The same steps in a program of its own: 0.1 %, 1.8 % and 0.6 % low on
    // these 16 cells across the bar, 0.8 %, 2.7 % and 1.5 % on 12.
    assert!(off(found.force[0], force[0]) < 0.01, "{:?}", found.force);
    assert!(off(found.force[1], force[1]) < 0.03, "{:?}", found.force);
    assert!(off(found.torque[2], torque) < 0.015, "{:?}", found.torque);
    let none = 1e-4 * force[0];
    assert!(found.force[2].abs() < none);
    assert!(found.torque[0].abs() < none * radius && found.torque[1].abs() < none * radius);
}

/// A bar near a ground that goes with the wind, in a very slow flow: Wannier,
/// "A contribution to the hydrodynamics of lubrication", Quart. Appl. Math. 8
/// (1950) 1-32. With its middle `d` above the ground it feels
/// `4 pi mu U / arcosh(d / a)`, no lift and, which is the surprise of it, no
/// torque about its middle.
#[test]
fn a_ground_raises_a_bars_drag_as_it_should() {
    let (radius, viscosity, speed) = (6.0f64, 0.1, 1e-3);
    let across = 24.3;
    let drag = |height: f64| {
        let s = (height * height - radius * radius).sqrt();
        let log = ((height + s) / (height - s)).ln();
        let field = move |p: Vec3| {
            let (x, y) = (p[0] - across, p[1]);
            if x * x + (y - height).powi(2) < radius * radius {
                return [0.0; 3];
            }
            let (plus, minus) = (s + y, s - y);
            let (k1, k2) = (x * x + plus * plus, x * x + minus * minus);
            let f = speed / log;
            let (a, b, c) = (-height * f, 2.0 * (height + s) * f, 2.0 * (height - s) * f);
            [
                speed
                    - 2.0 * (a + f * y) / k1 * (plus + k1 / k2 * minus)
                    - f * (k1 / k2).ln()
                    - b / k1 * (s + 2.0 * y - 2.0 * y * plus * plus / k1)
                    - c / k2 * (s - 2.0 * y + 2.0 * y * minus * minus / k2),
                2.0 * x / (k1 * k2) * (a + f * y) * (k2 - k1)
                    - 2.0 * b * x * y * plus / (k1 * k1)
                    - 2.0 * c * x * y * minus / (k2 * k2),
                0.0,
            ]
        };
        let found = slice(
            (2.0 * radius, [across, height]),
            [48, 36],
            viscosity,
            field,
            Side::Wall(Arc::new(move |_| [speed, 0.0, 0.0])),
            [across, height, 0.5],
            1200,
        );
        let exact = 4.0 * PI * viscosity * speed / (height / radius).acosh();
        println!("{height} up: {found:?} for {exact}");
        // In a program of its own 0.6 % and 0.3 % low, a lift of 1.7 % and
        // 0.9 % of the drag (what little inertia there is) and 0.3 % of its
        // torque about the bar's surface.
        assert!(off(found.force[0], exact) < 0.015, "{:?}", found.force);
        assert!(found.force[1].abs() < 0.03 * exact, "{:?}", found.force);
        assert!(
            found.torque[2].abs() < 0.01 * exact * radius,
            "{:?}",
            found.torque
        );
        found.force[0]
    };
    // 3 cells of air under the bar, then 6: arcosh 2 / arcosh 1.5.
    let more = drag(9.0) / drag(12.0);
    assert!(off(more, 1.3684) < 0.01, "{more}");
}

/// Two equal bars, one above the other in a row that goes on for ever, feel
/// twice what one feels in half the row, and the torque of both arms.
#[test]
fn two_bodies_feel_the_sum_of_their_forces() {
    const HALF: usize = 16;
    let solve = |count: usize| {
        let bars: Vec<Body> = (0..count)
            .map(|k| rod(6.0, [12.3, 8.4 + (k * HALF) as f64], -10.0, 10.0))
            .collect();
        let bodies = |grid: &VoxelGrid| cuts(grid, &bars);
        let start = Start::Uniform([0.05, 0.02, 0.0]);
        let tank = Tank::new(&single(
            [24, HALF * count, 1],
            periodic(),
            0.05,
            &bodies,
            start,
        ))
        .expect("a tank");
        last(&tank, 60)
    };
    let (one, two) = (solve(1), solve(2));
    assert!(one.force[0] > 0.0 && one.force[1] > 0.0);
    let size = one.force[0];
    for d in 0..3 {
        // Single precision, and the second bar's place rounded.
        assert!(
            (two.force[d] - 2.0 * one.force[d]).abs() < 1e-4 * size,
            "{two:?} for twice {one:?}"
        );
    }
    let arm = HALF as f64;
    let torque = 2.0 * one.torque[2] - arm * one.force[0];
    assert!(
        (two.torque[2] - torque).abs() < 1e-4 * size * arm,
        "{two:?} for twice {one:?}"
    );
}

fn grid(size: f64, cells: usize) -> VoxelGrid {
    VoxelGrid {
        origin: [0.0; 3],
        size,
        cells: [cells; 3],
    }
}

/// The same cells inside, and the same walls to `within` of a link.
fn same(a: &Cuts, b: &Cuts, within: f32) {
    assert!(a.solid == b.solid, "other cells inside");
    assert_eq!(a.links.len(), b.links.len());
    for (cell, q) in &a.links {
        let other = b.links.get(cell).expect("a wall in the same cell");
        for i in 0..Q {
            assert!(
                (q[i] < 0.0) == (other[i] < 0.0) && (q[i] - other[i]).abs() <= within,
                "cell {cell}, direction {i}: {} for {}",
                q[i],
                other[i]
            );
        }
    }
}

/// A body given twice is that body, one inside another is not there, and two
/// that reach into each other are the body of both.
#[test]
fn bodies_in_the_same_place_are_one() {
    let ball = sphere(9.3, [10.2, 9.7, 10.4]);
    let around = |bodies: &[Body]| cuts(&grid(1.0, 20), bodies);
    let alone = around(std::slice::from_ref(&ball));
    assert!(!alone.links.is_empty());
    same(&around(&[ball.clone(), ball.clone()]), &alone, 0.0);
    let inner = sphere(4.0, [10.4, 9.9, 10.1]);
    same(&around(&[ball.clone(), inner.clone()]), &alone, 0.0);
    same(&around(&[inner.clone(), ball.clone()]), &alone, 0.0);

    let long = |from: f64, to: f64| block([from, 5.3, 6.4], [to, 12.6, 11.7]);
    same(
        &around(&[long(3.2, 11.3), long(8.7, 16.6)]),
        &around(&[long(3.2, 16.6)]),
        1e-5,
    );

    // The numbers of the study too: the area seen is counted once.
    let numbers = |bodies: Vec<Body>| {
        let mut problem = wind(ball.clone(), 9.3, 50.0, 10.0);
        problem.bodies = bodies;
        Tunnel::new(&problem).expect("a tunnel").numbers
    };
    let one = numbers(vec![ball.clone()]);
    let twice = numbers(vec![ball.clone(), ball.clone()]);
    assert_eq!(twice.frontal_area, one.frontal_area);
    assert_eq!(twice.reynolds, one.reynolds);
    let filled = numbers(vec![ball.clone(), inner]);
    assert_eq!(filled.frontal_area, one.frontal_area);
}

/// A block whose faces lie on the cells' middles: the cells on its faces are
/// body, and the wall lies a whole link from every cell beside them. The cells
/// of 0.1 mm have no exact middles: a crossing at 1 + 1e-16 was missed, and the
/// wall put half a cell out. Where the rounding goes the wrong way hangs on the
/// cell the block begins at: with cells of 0.1 mm at the eighth.
#[test]
fn a_face_on_the_cells_middles_is_where_it_is() {
    const ACROSS: usize = 5;
    let cases = [1.0, 0.1, 0.3, 1.0 / 3.0]
        .into_iter()
        .flat_map(|size| (3..13_usize).map(move |first| (size, first)));
    for (size, first) in cases {
        let middles = [first, first + ACROSS - 1].map(|cell| cell as f64 + 0.5);
        let [low, high] = middles.map(|at| [at * size; 3]);
        let grid = grid(size, first + ACROSS + 3);
        let found = cuts(&grid, &[block(low, high)]);
        let along = first as i64..(first + ACROSS) as i64;
        let body = |cell: [i64; 3]| cell.iter().all(|c| along.contains(c));
        let mut links = 0;
        for (cell, solid) in found.solid.iter().enumerate() {
            let here = grid.cell_coords(cell).map(|c| c as i64);
            assert_eq!(*solid, body(here), "{size}, {first}: cell {here:?}");
            let Some(q) = found.links.get(&cell) else {
                continue;
            };
            for i in (0..Q).filter(|i| *i != 13) {
                let c = direction(i);
                let into = body([0, 1, 2].map(|d| here[d] + i64::from(c[d])));
                if into {
                    links += 1;
                    assert!(
                        (q[i] - 1.0).abs() < 1e-5,
                        "{size}, {first}: {here:?} {c:?}: {}",
                        q[i]
                    );
                }
            }
        }
        // From 5³ cells out along the 6, 12 and 8 directions of one, two and
        // three axes: 5³ - 4·5², 5³ - 4²·5 and 5³ - 4³ cells each.
        assert_eq!(links, 6 * 25 + 12 * 45 + 8 * 61, "{size}, {first}");
    }
}
