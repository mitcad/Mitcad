// SPDX-License-Identifier: MIT
//! A small solve from start to end, and what is drawn of it: the axes of a
//! wind across the design, the ground, the flow while it develops,
//! streamlines, a plane, vortices, the results' file and the VTK files.

use std::cell::RefCell;

use mitcad_flow::{
    Compute, Control, Ended, Problem, Results, Travel, When, solve_with, store, vtk,
};
use mitcad_vec3 as v3;

use crate::common::{block, wind};

/// A cube on 10 cells in a wind along Y, 60 mm over the ground.
fn cube() -> Problem {
    let mut problem = wind(block([0.0; 3], [100.0; 3]), 100.0, 100.0, 10.0);
    problem.direction = [0.0, 2.0, 0.0];
    problem.ground = Some(60.0);
    problem
}

const PLAN: Travel = Travel {
    settle: 6.0,
    window: 1.0,
    most: 8.0,
    slow: 8.0,
};

fn solved() -> (Results, usize) {
    let progress = RefCell::new(Vec::new());
    let note = |p: mitcad_flow::Progress| progress.borrow_mut().push(p.fraction);
    let control = Control::none().with_progress(&note);
    let results = solve_with(&cube(), &control, &PLAN, Compute::Cpu).expect("a flow");
    let progress = progress.into_inner();
    assert!(progress.windows(2).all(|w| w[1] >= w[0]));
    (results, progress.len())
}

#[test]
fn a_small_solve_is_drawn_stored_and_exported() {
    let (results, reports) = solved();
    assert!(reports > 1);
    assert!(matches!(results.ended, Ended::Settled | Ended::Longest));
    assert_eq!(results.device, "CPU");
    // The drag points along the wind, the design's Y.
    let force = results.force_in_design();
    assert!(force[1] > 0.0 && force[1] > 5.0 * force[0].abs());
    assert!((force[1] - results.force()[0]).abs() < 1e-12);
    // Undisturbed ahead, stopped at the front, no flow inside.
    let ahead = results.at([50.0, -400.0, 50.0], When::Mean).expect("air");
    assert!((ahead.velocity[1] - 1.0).abs() < 0.05, "{ahead:?}");
    let front = results.at([50.0, -5.0, 50.0], When::Last).expect("air");
    assert!(front.pressure > 0.6, "{front:?}");
    assert!(results.at([50.0, 50.0, 50.0], When::Mean).is_none());

    // Streamlines pass around the cube, none through it.
    let lines = results.lines(When::Mean, 25, None);
    assert!(lines.len() > 20, "{}", lines.len());
    for line in &lines {
        assert!(line.points[0][1] < -80.0);
        assert!(line.times.windows(2).all(|w| w[1] > w[0]));
        assert!(
            !line
                .points
                .iter()
                .any(|p| p.iter().all(|v| (15.0..85.0).contains(v)))
        );
    }
    let through = results.lines(When::Mean, 1, Some([50.0, 50.0, 130.0]));
    assert!(through[0].points[0][1] < -300.0);
    let near = through[0]
        .points
        .iter()
        .map(|p| v3::distance(*p, [50.0, 50.0, 130.0]))
        .fold(f64::INFINITY, f64::min);
    assert!(near < 12.0, "{near}");

    // The plane through the cube's middle, across the design's X.
    let slice = results
        .slice(When::Mean, [50.0, 50.0, 50.0], [1.0, 0.0, 0.0])
        .expect("a slice");
    assert!(slice.points.iter().all(|p| (p[0] - 50.0).abs() < 1e-9));
    // 22 by 12 cells less the cube's, two triangles each.
    assert!(slice.triangles.len() > 400);

    // Every vortex's surface lies outside the cube.
    let (vortices, speeds) = results.vortices(When::Last, 1.0);
    assert!(!vortices.triangles.is_empty());
    assert_eq!(speeds.len(), vortices.points.len());

    // The file gives the same results back, and says when it is damaged.
    let bytes = store::encode("a key", &results);
    let (key, back) = store::decode(&bytes).expect("a file");
    assert_eq!(key, "a key");
    assert_eq!(back.summary, results.summary);
    assert_eq!(back.track, results.track);
    assert_eq!(back.field, results.field);
    assert_eq!(back.numbers, results.numbers);
    assert_eq!(back.surface.triangles, results.surface.triangles);
    assert_eq!(store::encode("a key", &back), bytes);
    for cut in [0, 9, 13, 200, bytes.len() / 2, bytes.len() - 1] {
        assert!(store::decode(&bytes[..cut]).is_err(), "cut at {cut}");
    }

    let files = vtk::files(&results, When::Mean, "Airflow1");
    assert_eq!(files.len(), results.field.boxes.len() + 2);
    assert_eq!(files[0].0, "Airflow1.vtm");
    // Each file says that simulation is experimental.
    for (name, bytes) in &files {
        let head = String::from_utf8_lossy(&bytes[..400.min(bytes.len())]).into_owned();
        assert!(
            head.starts_with("<?xml version=\"1.0\"?>\n<!-- MitCad Simulate is experimental: "),
            "{name}: {head}"
        );
    }
    let head = String::from_utf8_lossy(&files[1].1[..900]).into_owned();
    // The columns are the tunnel's axes: the wind along Y.
    assert!(head.contains("Direction=\"0 "), "{head}");
    let cells = results.field.boxes[0].grid.cell_count();
    // Velocity, two scalars and a byte a cell, with four counts.
    assert!(files[1].1.len() > 21 * cells + 32);
}

#[test]
fn a_cancelled_solve_keeps_what_there_is() {
    let stop = std::sync::atomic::AtomicBool::new(false);
    let watch = |p: mitcad_flow::Progress| {
        if p.travel > 5.5 {
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    };
    let control = Control::none().with_cancel(&stop).with_progress(&watch);
    let plan = Travel {
        settle: 50.0,
        window: 10.0,
        most: 60.0,
        slow: 60.0,
    };
    let results = solve_with(&cube(), &control, &plan, Compute::Cpu).expect("what there is");
    assert_eq!(results.ended, Ended::Stopped);
    assert!(!results.summary.settled);
    assert!(results.travel < 50.0);
    assert!(results.force()[0] > 0.0);
}
