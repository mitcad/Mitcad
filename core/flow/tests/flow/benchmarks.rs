// SPDX-License-Identifier: MIT
//! The published cases at the sizes a study uses: minutes to hours, so they
//! run only with `MITCAD_FLOW_BENCHMARKS` set, to a case's name or to
//! `all`. Each prints all its rows of the crate's README, then fails when one
//! is outside its aim; the rows without an aim are written down.

use mitcad_flow::{Compute, Control, Results, Travel, When, solve_with};

use crate::cavity;
use crate::common::{Body, off, sphere, wind};
use crate::cylinder::{DRAG_20, channel};

pub fn asked(name: &str) -> bool {
    match std::env::var("MITCAD_FLOW_BENCHMARKS") {
        Ok(which) => which == "all" || which == name,
        Err(_) => false,
    }
}

/// The flow around a body. One the solver gives up on is a miss, told with the
/// others: the case's later flows still run.
fn solved(
    misses: &mut Misses,
    what: &str,
    body: Body,
    length: f64,
    reynolds: f64,
    cells: f64,
) -> Option<Results> {
    let problem = wind(body, length, reynolds, cells);
    match solve_with(
        &problem,
        &Control::none(),
        &Travel::default(),
        Compute::Auto,
    ) {
        Ok(results) => {
            println!(
                "{what}, Re {reynolds}, {cells} cells on {}: {:.0} s, {} after {:.0} lengths",
                results.device,
                results.seconds,
                results.ended.as_str(),
                results.travel
            );
            Some(results)
        }
        Err(error) => {
            println!("{what}, Re {reynolds}, {cells} cells: no flow, {error:?}");
            misses.hold(false, format!("{what} at Re {reynolds}: {error}"));
            None
        }
    }
}

pub fn row(what: &str, value: f64, published: f64) {
    println!(
        "| {what} | {value:.4} | {published} | {:+.1} % |",
        100.0 * (value / published - 1.0)
    );
}

/// The rows outside their aim, told together once every row is printed: a
/// miss does not cost the hours of the rows after it.
#[derive(Default)]
struct Misses(Vec<String>);

impl Misses {
    fn hold(&mut self, within: bool, what: impl Into<String>) {
        if !within {
            self.0.push(what.into());
        }
    }

    fn told(self) {
        assert!(self.0.is_empty(), "outside the aim: {}", self.0.join("; "));
    }
}

#[test]
fn the_cavity_at_128_cells() {
    if !asked("cavity") {
        return;
    }
    let mut misses = Misses::default();
    for (column, (reynolds, slides)) in [(100, 25.0), (400, 60.0), (1000, 120.0)]
        .into_iter()
        .enumerate()
    {
        let off = cavity::difference(128, column, slides);
        println!(
            "| cavity, Re {reynolds}, 128 cells | {:.2} % |",
            100.0 * off
        );
        misses.hold(off < 0.01, format!("Re {reynolds}"));
    }
    misses.told();
}

#[test]
fn the_rod_in_a_channel_at_40_cells() {
    if !asked("cylinder") {
        return;
    }
    let steady = channel(
        40,
        20.0,
        0.05,
        &Travel {
            settle: 50.0,
            window: 5.0,
            most: 60.0,
            slow: 60.0,
        },
    );
    row("rod, Re 20, drag", steady.force[0], DRAG_20);
    let mut misses = Misses::default();
    misses.hold(off(steady.force[0], DRAG_20) < 0.01, "drag at Re 20");
    let shedding = channel(
        40,
        100.0,
        0.05,
        &Travel {
            settle: 100.0,
            window: 10.0,
            most: 150.0,
            slow: 150.0,
        },
    );
    row("rod, Re 100, largest drag", shedding.most[0], 3.23);
    row("rod, Re 100, largest lift", shedding.most[2], 1.0);
    // Zero when no frequency is told.
    let often = shedding.shedding.unwrap_or(0.0);
    row("rod, Re 100, Strouhal number", often, 0.3);
    misses.hold(off(shedding.most[0], 3.23) < 0.03, "largest drag at Re 100");
    misses.hold(off(often, 0.3) < 0.02, "Strouhal number at Re 100");
    misses.told();
}

/// Johnson and Patel 1999 (`sphere.rs`): at 250 the wake tilts and holds
/// still, at 300 it sheds. Others' drag at 300 lies between 0.629 (measured
/// by Roos and Willmarth, 1971) and 0.679, their Strouhal numbers between
/// 0.134 and 0.139.
#[test]
fn the_sphere_to_300_at_64_cells() {
    if !asked("sphere") {
        return;
    }
    let mut misses = Misses::default();
    let ball = || sphere(100.0, [0.0; 3]);
    if let Some(steady) = solved(&mut misses, "sphere", ball(), 100.0, 100.0, 64.0) {
        let drag = steady.summary.force[0];
        row("sphere, Re 100, drag", drag, 1.08);
        misses.hold(off(drag, 1.08) < 0.05, "drag at Re 100");
    }
    if let Some(tilted) = solved(&mut misses, "sphere", ball(), 100.0, 250.0, 64.0) {
        let [drag, side, lift] = tilted.summary.force;
        row("sphere, Re 250, drag", drag, 0.70);
        row("sphere, Re 250, force across", side.hypot(lift), 0.0615);
        misses.hold(off(drag, 0.70) < 0.05, "drag at Re 250");
    }
    if let Some(shedding) = solved(&mut misses, "sphere", ball(), 100.0, 300.0, 64.0) {
        let [drag, side, lift] = shedding.summary.force;
        row("sphere, Re 300, drag", drag, 0.656);
        row("sphere, Re 300, force across", side.hypot(lift), 0.069);
        // Zero when no frequency is told.
        let often = shedding.summary.shedding.unwrap_or(0.0);
        row("sphere, Re 300, Strouhal number", often, 0.137);
        misses.hold(off(drag, 0.656) < 0.05, "drag at Re 300");
        misses.hold(off(often, 0.137) < 0.05, "Strouhal number at Re 300");
    }
    misses.told();
}

/// F. A. Morrison, "An Introduction to Fluid Mechanics", Cambridge
/// University Press, 2013: the drag of a smooth sphere, fitted to the
/// measurements.
fn morrison(re: f64) -> f64 {
    let a = re / 5.0;
    let b = re / 263_000.0;
    24.0 / re
        + 2.6 * a / (1.0 + a.powf(1.52))
        + 0.411 * b.powf(-7.94) / (1.0 + b.powf(-8.0))
        + re.powf(0.80) / 461_000.0
}

/// Above a Reynolds number of 1000 the wake is turbulent and the layer at
/// the surface thinner than the cells; written down, not required.
#[test]
fn the_sphere_to_10000_at_100_cells() {
    if !asked("sphere-fast") {
        return;
    }
    assert!(off(morrison(1000.0), 0.484) < 0.01);
    let mut misses = Misses::default();
    for reynolds in [1000.0, 3000.0, 10_000.0] {
        let ball = sphere(100.0, [0.0; 3]);
        let Some(results) = solved(&mut misses, "sphere", ball, 100.0, reynolds, 100.0) else {
            continue;
        };
        let drag = results.summary.force[0];
        row(
            &format!("sphere, Re {reynolds}, drag"),
            drag,
            morrison(reynolds),
        );
        if reynolds == 1000.0 {
            // Between the published computations' 0.451 and 0.534.
            misses.hold((0.451..0.534).contains(&drag), "drag at Re 1000");
        }
    }
    misses.told();
}

/// A flat plate of chord `c` and span `b`, turned nose up by `angle`.
fn plate(c: f64, b: f64, angle: f64) -> Body {
    // As thick as the published one, 0.037 of the chord.
    let (h, l, w) = (0.0185 * c, 0.5 * c, 0.5 * b);
    let (sin, cos) = angle.sin_cos();
    crate::common::block([-l, -w, -h], [l, w, h])
        .into_iter()
        .map(|t| t.map(|[x, y, z]| [x * cos + z * sin, y, z * cos - x * sin]))
        .collect()
}

/// Low plates at a Reynolds number of 300: Taira and Colonius, "Three-
/// dimensional flows around low-aspect-ratio flat-plate wings at low
/// Reynolds numbers", J. Fluid Mech. 623 (2009) 187-207, figure 7. The
/// lift at small angles is below Helmbold's for a wing without friction,
/// `2 π α / (√(1 + (2/A)²) + 2/A)`, their (3.1): the lift's row tells how far
/// it is from that.
#[test]
fn low_plates_at_300() {
    if !asked("plates") {
        return;
    }
    let c = 100.0;
    let mut misses = Misses::default();
    for aspect in [1.0, 2.0, 4.0] {
        for degrees in [10.0f64, 30.0] {
            let angle = degrees.to_radians();
            let what = format!("plate, aspect {aspect}, {degrees} degrees");
            let body = plate(c, aspect * c, angle);
            let Some(results) = solved(&mut misses, &what, body, c, 300.0, 40.0) else {
                continue;
            };
            // On the plate's own area.
            let scale = results.numbers.frontal_area / (aspect * c * c);
            let [drag, _, lift] = results.summary.force.map(|f| f * scale);
            let two = 2.0 / aspect;
            let helmbold = std::f64::consts::TAU * angle / ((1.0 + two * two).sqrt() + two);
            println!("| {what}, drag | {drag:.4} | | |");
            row(&format!("{what}, lift beside Helmbold's"), lift, helmbold);
            misses.hold(lift > 0.0 && drag > 0.0, format!("{what}, direction"));
            if degrees < 15.0 {
                misses.hold(lift < 1.05 * helmbold, format!("{what}, lift"));
            }
        }
    }
    misses.told();
}

/// The car body of Ahmed, Ramm and Faltin, SAE paper 840300 (1984), with
/// its back sloping 25 degrees: drag 0.285 at a Reynolds number of 4.3
/// million on its length. No agreement is expected (the layer at its
/// surface is a hundredth of a cell); the row says how far off a car is.
#[test]
fn a_car_body() {
    if !asked("car") {
        return;
    }
    let (length, width, height) = (1044.0, 389.0, 288.0);
    // The slope is 222 mm long; the rounded front stays square here.
    let slope = 25f64.to_radians();
    let (back, drop) = (222.0 * slope.cos(), 222.0 * slope.sin());
    let outline = [
        [0.0, 0.0],
        [length, 0.0],
        [length, height - drop],
        [length - back, height],
        [0.0, height],
    ];
    let at = |k: usize, y: f64| [outline[k % 5][0], y, outline[k % 5][1]];
    let mut body = Body::new();
    for k in 0..5 {
        let [a, b, c, d] = [at(k, 0.0), at(k + 1, 0.0), at(k + 1, width), at(k, width)];
        body.extend([[a, c, b], [a, d, c]]);
    }
    for k in 1..4 {
        body.push([at(0, 0.0), at(k, 0.0), at(k + 1, 0.0)]);
        body.push([at(0, width), at(k + 1, width), at(k, width)]);
    }
    // Its middle dimension is its width.
    let mut problem = wind(body, width, 4.3e6 * width / length, 64.0);
    problem.ground = Some(50.0);
    let results = solve_with(
        &problem,
        &Control::none(),
        &Travel::default(),
        Compute::Auto,
    )
    .expect("a flow");
    row(
        "car body, 25 degrees, drag",
        results.summary.force[0],
        0.285,
    );
    assert!(!results.numbers.checked);
    let ahead = results.at([-0.5 * length, 0.5 * width, 150.0], When::Mean);
    assert!(ahead.is_some_and(|at| at.velocity[0] > 0.5));
}
