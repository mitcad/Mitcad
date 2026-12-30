// SPDX-License-Identifier: MIT
//! The ways of solving a radiation against each other, floors, symmetry,
//! stopping and going on, and what is kept (D1, D2).

use std::f64::consts::FRAC_PI_6;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mitcad_acoustics::radiation::{estimate, field, power, read_results, together, write_results};
use mitcad_acoustics::{
    AcousticsError, Complex, Compute, Control, FrequencyResult, Method, Motion, Plane,
    RadiationResults, RadiationSettings, Surface, Symmetry, Vector, WallMode, Walls, decibels,
    solve_radiation,
};

use crate::meshes::{box_surface, capped_sphere, sphere};
use crate::sphere::{FALSE, problem, solve};

const ONE: Complex = Complex::new(1.0, 0.0);

/// The largest difference of two pressures at every point and source, dB,
/// where they are not under a hundredth of the loudest.
pub fn apart(a: &FrequencyResult, b: &FrequencyResult) -> f64 {
    let all = |one: &FrequencyResult| -> Vec<Complex> {
        one.pressure.iter().flatten().copied().collect()
    };
    let (a, b) = (all(a), all(b));
    assert_eq!(a.len(), b.len());
    let most = b.iter().fold(0.0f64, |m, p| m.max(p.norm()));
    assert!(most > 0.0);
    a.iter()
        .zip(&b)
        .filter(|(_, b)| b.norm() > 0.01 * most)
        .map(|(a, b)| decibels((a / b).norm()).abs())
        .fold(0.0, f64::max)
}

pub fn cap() -> Motion {
    Motion::Piston {
        groups: vec![1],
        direction: [0.0, 0.0, 1.0],
    }
}

/// Points around at 5 m, none on a plane of symmetry.
pub fn around() -> Vec<Vector> {
    (0..12)
        .map(|at| {
            let (turn, up) = (0.3 + FRAC_PI_6 * f64::from(at), -0.9 + 0.16 * f64::from(at));
            [
                5.0 * turn.cos() * f64::cos(up),
                5.0 * turn.sin() * f64::cos(up),
                5.0 * f64::sin(up),
            ]
        })
        .collect()
}

pub fn by(method: Method, compute: Compute) -> RadiationSettings {
    RadiationSettings {
        method,
        compute,
        ..RadiationSettings::default()
    }
}

#[test]
fn the_matrix_and_its_products_agree() {
    let waves = [0.5, FALSE[0], FALSE[2]];
    let mut problem = problem(capped_sphere(0.6, 0.16), vec![cap()], &waves, around());
    for symmetry in [Symmetry::Find, Symmetry::None] {
        problem.symmetry = symmetry;
        let direct = solve(&problem, &by(Method::Direct, Compute::Cpu));
        let iterative = solve(&problem, &by(Method::Iterative, Compute::Cpu));
        for (a, b) in direct.solved.iter().zip(&iterative.solved) {
            assert!(apart(a, b) < 0.05, "{} Hz: {} dB", a.frequency, apart(a, b));
            assert_eq!((a.method, b.method), (Method::Direct, Method::Iterative));
            assert_eq!(a.iterations, 0);
            assert!((1..60).contains(&b.iterations), "{}", b.iterations);
            assert_eq!(b.device, "CPU");
        }
    }
}

/// Two slivers side by side, as the small faces of a body leave them: in
/// single precision what cancels between them leaves some 4e-4 of the right
/// side, over the goal of 1e-5, and the iteration still gets there.
#[test]
fn slivers_do_not_stop_the_iteration() {
    let mut surface = box_surface([0.2, 0.3, 0.4], 0.1, &|p| u32::from(p[2] > 0.199));
    let front = surface.groups.iter().position(|group| *group == 1);
    let at = front.expect("a front");
    // One cell's two halves, each with a point 0.3 mm from the diagonal
    // between them.
    let [a, b, c] = surface.triangles[at];
    let d = surface.triangles[at + 1][2];
    let place = |node: u32| surface.nodes[node as usize];
    let middle: Vector = std::array::from_fn(|i| 0.5 * (place(a)[i] + place(c)[i]));
    let beside = [b, d].map(|to| -> Vector {
        let way: Vector = std::array::from_fn(|i| place(to)[i] - middle[i]);
        let share = 3e-4 / way.iter().map(|v| v * v).sum::<f64>().sqrt();
        std::array::from_fn(|i| middle[i] + share * way[i])
    });
    let p = surface.nodes.len() as u32;
    let q = p + 1;
    surface.nodes.extend(beside);
    surface.triangles.splice(
        at..at + 2,
        [
            [a, b, p],
            [b, c, p],
            [c, a, p],
            [a, c, q],
            [c, d, q],
            [d, a, q],
        ],
    );
    surface.groups.splice(at..at + 2, [1; 6]);
    let mut problem = problem(surface, vec![cap()], &[5.0], around());
    problem.symmetry = Symmetry::None;
    let direct = solve(&problem, &by(Method::Direct, Compute::Cpu));
    let iterative = solve(&problem, &by(Method::Iterative, Compute::Cpu));
    let (direct, iterative) = (&direct.solved[0], &iterative.solved[0]);
    assert_eq!(iterative.elements, 108);
    assert!(
        (1..60).contains(&iterative.iterations),
        "{}",
        iterative.iterations
    );
    let off = apart(direct, iterative);
    assert!(off < 0.001, "{off} dB");
}

/// A port in one side of a box that is alike on both, where the other side's
/// elements do not fit it: it pushes its own air, not that of the elements
/// whose middles happen to lie in its image.
#[test]
fn a_mouth_on_one_side_alone_keeps_its_area() {
    let on_side = |p: Vector| p[0] > 0.099;
    let mouth =
        |p: Vector| on_side(p) && (p[1] - 0.05).abs() < 0.049 && (p[2] - 0.05).abs() < 0.049;
    // Two cells of 50 mm each way, then a third wider than they were.
    let mut surface = box_surface([0.2, 0.3, 0.4], 0.0501, &|p| u32::from(mouth(p)));
    for node in &mut surface.nodes {
        if on_side(*node) && (node[1] - 0.05).abs() < 0.051 && (node[2] - 0.05).abs() < 0.051 {
            node[1] = 0.05 + 1.3 * (node[1] - 0.05);
            node[2] = 0.05 + 1.3 * (node[2] - 0.05);
        }
    }
    let mouth = Motion::Mouth { groups: vec![1] };
    let mut problem = problem(surface, vec![mouth], &[2.0], around());
    let found = solve(&problem, &RadiationSettings::default());
    problem.symmetry = Symmetry::None;
    let whole = solve(&problem, &RadiationSettings::default());
    let off = apart(&found.solved[0], &whole.solved[0]);
    assert!(off < 0.3, "{off} dB");
}

#[test]
fn a_quarter_gives_what_the_whole_does() {
    // A cone off the middle of a symmetric box's front, and a mouth on its
    // side: each is even and odd about both planes.
    let front = |p: Vector| {
        // Whole cells of the mesh, so that its mirror images have them too.
        if p[2] > 0.199 && (p[0] - 0.0333).abs() < 0.033 && (p[1] - 0.05).abs() < 0.033 {
            1
        } else {
            2 * u32::from(p[0] > 0.099 && p[1] < -0.017 && p[2] < 0.0)
        }
    };
    let surface = box_surface([0.2, 0.3, 0.4], 0.034, &front);
    let sources = vec![cap(), Motion::Mouth { groups: vec![2] }];
    // 550 Hz and 1650 Hz.
    let mut problem = problem(surface, sources, &[10.0, 30.0], around());
    let quarter = solve(&problem, &RadiationSettings::default());
    problem.symmetry = Symmetry::None;
    let whole = solve(&problem, &RadiationSettings::default());
    for (a, b) in quarter.solved.iter().zip(&whole.solved) {
        assert!(3 * a.elements < b.elements);
        // The two have other elements at the planes: beside the loudest place
        // they are near each other everywhere, also where little is heard.
        let all = |one: &FrequencyResult| -> Vec<Complex> {
            one.pressure.iter().flatten().copied().collect()
        };
        let (found, wanted) = (all(a), all(b));
        let most = wanted.iter().fold(0.0f64, |m, p| m.max(p.norm()));
        for (one, other) in found.iter().zip(&wanted) {
            let off = (one.norm() - other.norm()).abs() / most;
            assert!(off < 0.015, "{} Hz: {off}", a.frequency);
        }
        for speeds in [[ONE, ONE], [ONE, -ONE * 2.0]] {
            let ratio = power(a, &speeds) / power(b, &speeds);
            assert!((ratio - 1.0).abs() < 0.035, "{ratio}");
        }
        // What one source feels of another is the same both ways.
        let (one, other) = (b.load[0][1], b.load[1][0]);
        assert!(
            (one - other).norm() < 0.08 * one.norm(),
            "{one} and {other}"
        );
    }
}

#[test]
fn a_floor_is_a_mirror() {
    // A sphere over a floor, and two spheres that pulsate together.
    let lifted = |by: f64| {
        let mut one = sphere(1.0, 2, &|_| 0);
        one.nodes.iter_mut().for_each(|node| node[2] += by);
        one
    };
    let mut both = lifted(1.5);
    let below = lifted(-1.5);
    let first = both.nodes.len() as u32;
    both.nodes.extend(&below.nodes);
    both.triangles
        .extend(below.triangles.iter().map(|t| t.map(|node| node + first)));
    both.groups.extend(&below.groups);
    let points = vec![[4.0, 0.0, 2.0], [0.0, 3.0, 0.5], [0.0, 0.0, 5.0]];
    let mouth = vec![Motion::Mouth { groups: vec![0] }];
    let mut over = problem(lifted(1.5), mouth.clone(), &[1.0, 2.5], points.clone());
    over.floors = vec![Plane {
        point: [0.0; 3],
        normal: [0.0, 0.0, 1.0],
    }];
    over.symmetry = Symmetry::None;
    let mut pair = problem(both, mouth, &[1.0, 2.5], points);
    pair.symmetry = Symmetry::None;
    let settings = RadiationSettings::default();
    let (over_floor, pair) = (solve(&over, &settings), solve(&pair, &settings));
    for (a, b) in over_floor.solved.iter().zip(&pair.solved) {
        assert!(apart(a, b) < 0.02, "{} dB", apart(a, b));
        // The mirror's half of the power goes into the mirror's room.
        assert!((2.0 * power(a, &[ONE]) / power(b, &[ONE]) - 1.0).abs() < 0.01);
    }
    // Sunk into it the sphere is refused.
    over.surfaces = vec![lifted(0.5)];
    let sunk = solve_radiation(
        &over,
        &settings,
        &Control::none(),
        RadiationResults::default(),
        &mut |_| {},
    );
    assert!(matches!(sunk, Err(AcousticsError::Setup(_))));
}

#[test]
fn a_panels_modes_move_the_outside() {
    // A mode that moves a whole sphere up at a unit speed is a piston over
    // all of it.
    let surface = sphere(1.0, 2, &|_| 1);
    let walls = Walls {
        nodes: surface.nodes.clone(),
        triangles: surface.triangles.clone(),
        modes: vec![WallMode {
            frequency: 50.0,
            mass: 1.0,
            loss: 0.0,
            shape: vec![[0.0, 0.0, 0.5]; surface.nodes.len()],
        }],
    };
    let panel = Motion::Walls {
        groups: vec![1],
        walls: Arc::new(walls),
        // By mode, then by frequency.
        speeds: Arc::new(vec![vec![ONE * 2.0, ONE * 4.0]]),
    };
    let problem = problem(surface, vec![cap(), panel], &[1.0, 2.0], around());
    let results = solve(&problem, &RadiationSettings::default());
    for (one, times) in results.solved.iter().zip([1.0, 2.0]) {
        for (cap, panel) in one.pressure[0].iter().zip(&one.pressure[1]) {
            assert!((cap * times - panel).norm() < 1e-4 * panel.norm().max(1.0));
        }
        let sum = together(one, &[ONE, -ONE / times]);
        assert!(sum.iter().all(|p| p.norm() < 1e-2), "{sum:?}");
    }
}

#[test]
fn a_stopped_run_goes_on_where_it_was() {
    let waves = [0.5, 1.0, 1.5];
    let surface = sphere(1.0, 2, &|p| u32::from(p[2] > 0.8));
    let problem = problem(surface, vec![cap()], &waves, around());
    let settings = RadiationSettings {
        keep_surfaces: true,
        ..by(Method::Direct, Compute::Cpu)
    };
    let whole = solve(&problem, &settings);
    let stop = AtomicBool::new(false);
    let told = std::cell::RefCell::new(Vec::new());
    let progress = |now: mitcad_acoustics::Progress| told.borrow_mut().push(now.fraction);
    let control = Control::none().with_cancel(&stop).with_progress(&progress);
    let part = solve_radiation(
        &problem,
        &settings,
        &control,
        RadiationResults::default(),
        &mut |_| stop.store(true, Ordering::Relaxed),
    )
    .expect("what was solved");
    assert!(!part.complete);
    assert_eq!(part.solved.len(), 1);
    assert!(told.borrow().windows(2).all(|two| two[0] <= two[1]));

    // Kept as bytes and read again it goes on with the other two.
    let bytes = write_results(&part);
    let part = read_results(&bytes).expect("the same results");
    assert_eq!(part.solved[0].pressure, whole.solved[0].pressure);
    let mut more = 0;
    let done = solve_radiation(&problem, &settings, &Control::none(), part, &mut |_| {
        more += 1
    })
    .expect("the rest");
    assert!(done.complete);
    assert_eq!((more, done.solved.len()), (2, 3));
    for (a, b) in done.solved.iter().zip(&whole.solved) {
        assert_eq!(a.frequency, b.frequency);
        assert!(apart(a, b) < 1e-3);
    }

    // The field from what is kept on the surface is that of the points; the
    // inside of the box hears nothing.
    let one = &done.solved[0];
    let kept = one.surface.as_ref().expect("a surface");
    let mut points = around();
    points.push([0.1, 0.0, 0.2]);
    let found = field(&problem, kept, one.frequency, &points, &Control::none()).expect("a field");
    for (a, b) in found[0].iter().zip(&one.pressure[0]) {
        assert!((a - b).norm() < 1e-4 * b.norm(), "{a} for {b}");
    }
    // Beside the sound at the surface, five times nearer: a mesh of a hundred
    // elements leaves a little.
    assert!(found[0][12].norm() < 0.2 * 5.0 * found[0][0].norm());

    // Bytes that are not whole, or something else, are refused.
    for damaged in [
        &bytes[..bytes.len() - 3],
        &bytes[..9],
        b"something else",
        b"",
    ] {
        assert!(matches!(
            read_results(damaged),
            Err(AcousticsError::Damaged(_))
        ));
    }
}

#[test]
fn the_memory_decides_the_way() {
    let surface = sphere(1.0, 3, &|_| 0);
    let mut problem = problem(
        surface,
        vec![Motion::Mouth { groups: vec![0] }],
        &[1.0],
        Vec::new(),
    );
    problem.symmetry = Symmetry::None;
    let ahead = |settings: &RadiationSettings, memory: u64| {
        let control = Control::none().with_gpu(false).with_memory(memory);
        estimate(&problem, settings, &control)
    };
    let direct = by(Method::Direct, Compute::Cpu);
    // 1280 elements: a matrix of 26 MB.
    let whole = ahead(&direct, 1 << 30).expect("an estimate");
    assert!(whole.frequencies[0].memory > 16 * 1280 * 1280);
    assert_eq!(whole.device, "CPU");
    let little = ahead(&direct, 20 << 20);
    assert!(matches!(little, Err(AcousticsError::Memory { .. })));
    let settings = RadiationSettings::default();
    let little = ahead(&settings, 20 << 20).expect("an estimate");
    assert_eq!(little.frequencies[0].method, Method::Iterative);
    assert!(ahead(&settings, 1 << 20).is_err());
}

#[test]
fn a_surface_that_is_none_is_refused() {
    let good = sphere(1.0, 1, &|_| 1);
    let settings = RadiationSettings::default();
    let refused = |surface: Surface, sources: Vec<Motion>, waves: &[f64]| {
        let problem = problem(surface, sources, waves, Vec::new());
        solve_radiation(
            &problem,
            &settings,
            &Control::none(),
            RadiationResults::default(),
            &mut |_| {},
        )
        .is_err()
    };
    assert!(!refused(good.clone(), vec![cap()], &[1.0]));
    assert!(refused(good.clone(), Vec::new(), &[1.0]));
    assert!(refused(good.clone(), vec![cap()], &[0.0]));
    assert!(refused(
        good.clone(),
        vec![Motion::Mouth { groups: vec![7] }],
        &[1.0]
    ));
    let mut torn = good;
    torn.triangles[0][1] = 9_999;
    assert!(refused(torn, vec![cap()], &[1.0]));
}
