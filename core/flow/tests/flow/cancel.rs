// SPDX-License-Identifier: MIT
//! A cancel reaches every stage of a solve (mitcad#6426): finding the bodies
//! in the cells and filling them, filling the device, the steps, and the
//! whole solve ends within two seconds of it, at whatever time it comes.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use mitcad_flow::cpu::Cpu;
use mitcad_flow::{
    Backend, Compute, Control, Ended, FlowError, Problem, Travel, Tunnel, solve_with,
};

use crate::common::{block, wind};

/// The longest a cancel may wait (the ticket's two seconds).
const IN_TIME: Duration = Duration::from_secs(2);

fn cube() -> Problem {
    wind(block([0.0; 3], [100.0; 3]), 100.0, 100.0, 10.0)
}

/// A stop that says yes from its `after`-th look on, counting the looks.
fn stop_after(after: usize, looks: &AtomicUsize) -> impl Fn() -> bool + '_ {
    move || looks.fetch_add(1, Ordering::Relaxed) >= after
}

#[test]
fn filling_the_cells_stops_at_each_of_its_looks() {
    let tunnel = Tunnel::new(&cube()).expect("a tunnel");
    // Every look of a whole filling, counted.
    let looks = AtomicUsize::new(0);
    tunnel
        .tank_until(&stop_after(usize::MAX, &looks))
        .expect("a tank");
    let total = looks.load(Ordering::Relaxed);
    assert!(total > 10, "the filling looks only {total} times");
    // A stop at a dozen of them: the first, the last and between, each in
    // the bodies' cells (cuts_until), a box's planes or between the boxes.
    let every = (total / 12).max(1);
    for after in (0..total).step_by(every).chain([total - 1]) {
        let looks = AtomicUsize::new(0);
        let made = tunnel.tank_until(&stop_after(after, &looks));
        assert!(
            matches!(made, Err(FlowError::Cancelled)),
            "a stop at look {after} of {total} did not end the filling"
        );
        // Nothing more after the stop than the look that ends each part.
        assert!(looks.load(Ordering::Relaxed) <= after + 4);
    }
}

#[test]
fn filling_the_cpu_stops_and_its_steps_stop_within_a_step() {
    let tank = Tunnel::new(&cube())
        .expect("a tunnel")
        .tank()
        .expect("a tank");
    let set = AtomicBool::new(true);
    assert!(matches!(
        Cpu::new_until(&tank, 1, Some(&set)),
        Err(FlowError::Cancelled)
    ));
    let flag = AtomicBool::new(false);
    let mut cpu = Cpu::new_until(&tank, 1, Some(&flag)).expect("the CPU filled");
    let mut samples = Vec::new();
    cpu.run(3, false, &mut samples).expect("three steps");
    assert_eq!(samples.len(), 3);
    // Set while the CPU steps far more than it could in the time.
    let waited = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(20));
            flag.store(true, Ordering::Relaxed);
        });
        let began = Instant::now();
        let ran = cpu.run(1_000_000, true, &mut samples);
        assert_eq!(ran, Err(FlowError::Cancelled));
        began.elapsed()
    });
    assert!(waited < IN_TIME, "the steps went on {waited:?}");
    // Whole steps' samples only, and the flow is still read.
    assert!(samples.len() < 1_000_003);
    for level in 0..tank.levels.len() {
        let now = cpu.now(level).expect("the flow");
        assert!(now.iter().flatten().all(|v| v.is_finite()));
        assert!(cpu.mean(level).is_ok());
    }
}

#[test]
fn a_long_step_stops_inside_and_its_flow_is_not_kept() {
    let tank = Tunnel::new(&cube())
        .expect("a tunnel")
        .tank()
        .expect("a tank");
    // A step that may be torn at once, as one of a box too large to step
    // within a second.
    let flag = AtomicBool::new(false);
    let mut cpu = Cpu::new_until(&tank, 1, Some(&flag)).expect("the CPU filled");
    cpu.set_tear_after(Duration::ZERO);
    let mut samples = Vec::new();
    cpu.run(2, false, &mut samples).expect("two steps");
    assert!(cpu.whole());
    let waited = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(20));
            flag.store(true, Ordering::Relaxed);
        });
        let began = Instant::now();
        assert_eq!(
            cpu.run(1_000_000, true, &mut samples),
            Err(FlowError::Cancelled)
        );
        began.elapsed()
    });
    assert!(waited < IN_TIME, "the steps went on {waited:?}");
    // Stopped between two steps or inside one: whole only in the first case,
    // and then every step taken gave its sample.
    if cpu.whole() {
        assert!(samples.len() >= 2);
    }
    // A step shorter than a second is never torn: it ends first.
    let flag = AtomicBool::new(false);
    let mut cpu = Cpu::new_until(&tank, 1, Some(&flag)).expect("the CPU filled");
    std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(20));
            flag.store(true, Ordering::Relaxed);
        });
        assert_eq!(
            cpu.run(1_000_000, true, &mut samples),
            Err(FlowError::Cancelled)
        );
    });
    assert!(cpu.whole(), "a short step was torn");
}

#[cfg(feature = "gpu")]
#[test]
fn filling_the_gpu_stops_and_frees_it_for_the_next_solve() {
    use mitcad_flow::gpu::{Gpu, any};
    let Some(device) = any() else {
        println!("skipped: no GPU on this machine");
        return;
    };
    let tank = Tunnel::new(&cube())
        .expect("a tunnel")
        .tank()
        .expect("a tank");
    let set = AtomicBool::new(true);
    assert!(matches!(
        Gpu::new_until(device.clone(), &tank, Some(&set)),
        Err(FlowError::Cancelled)
    ));
    // Stopped between two submissions, with whole steps.
    let flag = AtomicBool::new(false);
    let mut gpu = Gpu::new_until(device.clone(), &tank, Some(&flag)).expect("the GPU filled");
    let mut samples = Vec::new();
    gpu.run(2, false, &mut samples).expect("two steps");
    flag.store(true, Ordering::Relaxed);
    assert_eq!(gpu.run(10, false, &mut samples), Err(FlowError::Cancelled));
    assert_eq!(samples.len(), 2);
    drop(gpu);
    // The device takes the next solve.
    let mut next = Gpu::new(device, &tank).expect("the GPU again");
    next.run(2, false, &mut samples).expect("two steps again");
    assert_eq!(samples.len(), 4);
}

#[test]
fn a_solve_cancelled_at_any_time_ends_within_two_seconds() {
    let problem = cube();
    // Long enough that nothing ends it but the cancel.
    let plan = Travel {
        settle: 1000.0,
        window: 10.0,
        most: 2000.0,
        slow: 2000.0,
    };
    for delay in [0, 1, 5, 20, 80] {
        let flag = AtomicBool::new(false);
        let set_at = std::sync::Mutex::new(None);
        let (ended, returned) = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(delay));
                *set_at.lock().expect("the time") = Some(Instant::now());
                flag.store(true, Ordering::Relaxed);
            });
            let control = Control::none().with_cancel(&flag).with_gpu(false);
            let solved = solve_with(&problem, &control, &plan, Compute::Cpu);
            (solved, Instant::now())
        });
        let set_at = set_at.lock().expect("the time").expect("the flag set");
        let waited = returned.saturating_duration_since(set_at);
        assert!(
            waited < IN_TIME,
            "cancelled after {delay} ms, it ended {waited:?} later"
        );
        match ended {
            Err(FlowError::Cancelled) => {}
            Ok(results) => assert_eq!(results.ended, Ended::Stopped),
            Err(other) => panic!("cancelled after {delay} ms, it ended with {other}"),
        }
    }
}
