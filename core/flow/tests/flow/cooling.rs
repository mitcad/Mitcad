// SPDX-License-Identifier: MIT
//! Whole cooling solves (mitcad#6431), on few cells: what they give, that it
//! adds up, and what is refused.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use mitcad_flow::cooling_solve::{Warming, solve_cooling_with};
use mitcad_flow::openings::{fan_pressure, vent_loss};
use mitcad_flow::{
    BodyHeat, Compute, Control, CooledBody, CoolingProblem, Detail, Ended, FlowError, Opening,
    OpeningKind, Progress, Room, When, cooling_results, cooling_store,
};

use crate::common::{Body, block, off};

/// A heat sink with upright fins: `size` its width (X), its height (Z) and its
/// base's thickness (Y); `fins`: how many, how thick, how deep. Each face has
/// its triangles' number.
pub fn sink(size: [f64; 3], fins: (usize, f64, f64)) -> (Body, Vec<u32>) {
    let (count, thick, deep) = fins;
    let pitch = (size[0] - thick) / (count - 1) as f64;
    let places: Vec<[f64; 2]> = (0..count)
        .map(|k| {
            let left = k as f64 * pitch;
            let right = if k + 1 == count {
                size[0]
            } else {
                left + thick
            };
            [left, right]
        })
        .collect();
    finned(size, &places, deep)
}

/// [`sink`] with its fins' sides, from the first to the last along X.
pub fn finned(size: [f64; 3], fins: &[[f64; 2]], deep: f64) -> (Body, Vec<u32>) {
    let [width, height, base] = size;
    // Its outline from above, counter-clockwise.
    let mut outline = vec![[0.0, 0.0], [width, 0.0]];
    if fins.last().is_some_and(|[_, right]| *right < width) {
        outline.push([width, base]);
    }
    for [left, right] in fins.iter().rev() {
        if *right < width {
            outline.push([*right, base]);
        }
        outline.push([*right, base + deep]);
        outline.push([*left, base + deep]);
        if *left > 0.0 {
            outline.push([*left, base]);
        }
    }
    if fins.first().is_some_and(|[left, _]| *left > 0.0) {
        outline.push([0.0, base]);
    }
    let mut body = Body::new();
    let mut faces = Vec::new();
    for (k, [x, y]) in outline.iter().enumerate() {
        let [p, q] = outline[(k + 1) % outline.len()];
        let [a, b, c, d] = [[*x, *y, 0.0], [p, q, 0.0], [p, q, height], [*x, *y, height]];
        body.extend([[a, b, c], [a, c, d]]);
        faces.extend([k as u32; 2]);
    }
    let mut cap = |[x, y]: [f64; 2], [p, q]: [f64; 2]| {
        for (face, z) in [(0, 0.0), (1, height)] {
            let [a, b, c, d] = [[x, y, z], [p, y, z], [p, q, z], [x, q, z]];
            if face == 0 {
                body.extend([[a, c, b], [a, d, c]]);
            } else {
                body.extend([[a, b, c], [a, c, d]]);
            }
            faces.extend([(outline.len() + face) as u32; 2]);
        }
    };
    cap([0.0, 0.0], [width, base]);
    for [left, right] in fins {
        cap([*left, base], [*right, base + deep]);
    }
    (body, faces)
}

pub fn body(surface: Body, conductivity: f64, emissivity: f64, heat: BodyHeat) -> CooledBody {
    let faces = (0..surface.len() as u32).map(|t| t / 2).collect();
    CooledBody {
        surface,
        faces,
        conductivity,
        emissivity,
        heat,
    }
}

pub fn problem(bodies: Vec<CooledBody>, cell: f64) -> CoolingProblem {
    CoolingProblem {
        bodies,
        openings: Vec::new(),
        ambient: 25.0,
        height: 0.0,
        wind: None,
        down: [0.0, 0.0, -1.0],
        detail: Detail::Cell(cell),
    }
}

const SHORT: Warming = Warming {
    settle: 4.0,
    window: 1.0,
    most: 8.0,
    every: 0.1,
};

/// A small heat sink in still air: warm by what a hand's rule gives, its heat in
/// balance over its body and over its faces, warm air rising above it.
#[test]
fn a_small_heat_sink_gives_the_heat_made_in_it() {
    let (surface, faces) = sink([40.0, 40.0, 6.0], (3, 5.0, 20.0));
    let count = *faces.iter().max().expect("faces") as usize + 1;
    let power = 4.0;
    let problem = problem(
        vec![CooledBody {
            surface,
            faces,
            conductivity: 200.0,
            emissivity: 0.9,
            heat: BodyHeat::Power(power),
        }],
        4.0,
    );
    let mut results =
        solve_cooling_with(&problem, &Control::none(), &SHORT, Compute::Cpu).expect("a cooling");
    let sink = results.bodies[0];
    println!(
        "{:.1} s, {:?}: {:.1} °C, {:.2} W to the air, {:.2} W radiated",
        results.flow.seconds, results.flow.ended, sink.highest, sink.air, sink.radiated
    );
    // 9000 mm² that give 6 to 18 W/(m² K) together.
    let warmth = sink.highest - problem.ambient;
    assert!((20.0..80.0).contains(&warmth), "{warmth}");
    assert!(sink.highest - sink.mean < 1.0, "{sink:?}");
    assert!(results.balance.abs() < 0.01, "{}", results.balance);
    // Counted in the solver's heat and back: the same but for the last bits.
    assert!(off(sink.power, power) < 1e-12, "{}", sink.power);
    assert!(sink.radiated > 0.1 * power && sink.air > 0.2 * power);
    let resistance = results.resistance().expect("a resistance");
    assert!(off(resistance, warmth / power) < 0.02, "{resistance}");

    assert_eq!(results.faces.len(), count);
    let sum = |value: fn(&cooling_results::FaceResult) -> f64| -> f64 {
        results.faces.iter().map(value).sum()
    };
    assert!(off(sum(|f| f.air), sink.air) < 1e-6);
    assert!(off(sum(|f| f.radiated), sink.radiated) < 1e-6);
    for face in &results.faces {
        let air = face.coefficient(problem.ambient, false).unwrap_or(0.0);
        let both = face
            .coefficient(problem.ambient, true)
            .expect("a coefficient");
        assert!(air <= both && both < 60.0, "{face:?}: {air}, {both}");
    }

    let inside = results.temperature_at([20.0, 3.0, 20.0]).expect("inside");
    assert!((inside - sink.mean).abs() < 1.5, "{inside}");
    let beside = results.temperature_at([-40.0, 3.0, 20.0]).expect("beside");
    assert!(beside < problem.ambient + 0.2 * warmth, "{beside}");
    let above = results
        .flow
        .at([20.0, 15.0, 60.0], When::Mean)
        .expect("above");
    assert!(above.velocity[2] > 0.0, "{above:?}");
    let skin = results.surface_temperatures();
    assert_eq!(skin.len(), results.flow.surface.points.len());
    assert!(
        skin.iter()
            .all(|t| *t > problem.ambient - 1.0 && *t < sink.highest + 1.0)
    );
    assert!(!results.lines(12, None).is_empty());
    let cut = results
        .slice([20.0, 0.0, 0.0], [1.0, 0.0, 0.0])
        .expect("a cut");
    assert_eq!(cut.points.len(), cut.temperatures.len());
    let warnings = results.warnings(&["Sink".to_owned()]);
    assert!(!results.checked());
    assert!(warnings.iter().any(|w| w == cooling_results::NOT_CHECKED));
    assert!(warnings[0].starts_with("Sink is thinner"), "{warnings:?}");

    let file = cooling_store::encode("key", &results);
    let (key, read) = cooling_store::decode(&file).expect("the file");
    assert_eq!(key, "key");
    assert!(read == results);
    for damaged in [&file[..file.len() - 3], &file[1..], &[]] {
        assert!(matches!(
            cooling_store::decode(damaged),
            Err(FlowError::Damaged(_))
        ));
    }

    // Were its cells fine enough and its end reached, it would be checked in a
    // measured range that has its Rayleigh number, and not beside that range,
    // nor in a wind.
    let rayleigh = results.rayleigh;
    assert!(rayleigh > 1e3, "{rayleigh}");
    let around = Some((0.5 * rayleigh, 2.0 * rayleigh));
    assert!(!results.checked_in(around));
    (results.numbers.thin, results.numbers.narrow) = (None, false);
    results.flow.ended = Ended::Settled;
    assert!(results.checked_in(around));
    assert!(!results.checked_in(Some((2.0 * rayleigh, 4.0 * rayleigh))));
    assert!(!results.checked_in(Some((0.2 * rayleigh, 0.5 * rayleigh))));
    assert!(!results.checked_in(None));
    results.windy = true;
    assert!(!results.checked_in(around));
}

/// A case with a heater on its floor, a vent in one end and a fan in the other:
/// what comes in goes out, and the fan is on its curve.
#[test]
fn a_fan_in_a_case_works_on_its_curve() {
    let mut case = block([0.0; 3], [80.0, 40.0, 40.0]);
    let ends = [case[8..10].to_vec(), case[10..12].to_vec()];
    case.extend(
        block([6.0; 3], [74.0, 34.0, 34.0])
            .into_iter()
            .map(|[a, b, c]| [a, c, b]),
    );
    let heater = block([30.0, 14.0, 6.0], [50.0, 26.0, 14.0]);
    let mut problem = problem(
        vec![
            body(case, 0.2, 0.9, BodyHeat::None),
            body(heater, 200.0, 0.2, BodyHeat::Power(2.0)),
        ],
        4.0,
    );
    let curve = vec![[0.0, 8.0], [0.002, 0.0]];
    let [near, far] = ends;
    problem.openings = vec![
        Opening {
            face: far,
            kind: OpeningKind::Fan {
                curve: curve.clone(),
                inward: false,
            },
        },
        Opening {
            face: near,
            kind: OpeningKind::Vent { open: 0.6 },
        },
    ];
    let results =
        solve_cooling_with(&problem, &Control::none(), &SHORT, Compute::Cpu).expect("a cooling");
    println!("{:.1} s: {:?}", results.flow.seconds, results.openings);
    let [fan, vent] = results.openings[..] else {
        panic!("{:?}", results.openings);
    };
    assert!(fan.fan && !vent.fan);
    // The vent's flow is counted out of its face, and the air comes in there.
    assert!(fan.flow > 2e-4 && vent.flow < 0.0);
    assert!(off(-vent.flow, fan.flow) < 0.15);
    assert!(off(fan.pressure, fan_pressure(&curve, fan.flow)) < 0.1);
    let speed = vent.flow / 1600e-6;
    let lost = 0.5 * results.flow.fluid.density * vent_loss(0.6) * speed * speed;
    assert!(off(vent.pressure, lost) < 0.1, "{lost}");
    assert!(vent.pressure < fan.pressure);
    let [case, heater] = results.bodies[..] else {
        panic!("{:?}", results.bodies);
    };
    assert!(heater.mean > case.mean && case.mean > problem.ambient);
    // The heater passes some on to the floor it stands on.
    assert!(heater.touching > 0.0);
    assert!(off(-case.touching, heater.touching) < 0.01);
}

/// A held block in a wind, stopped once there is something to keep.
#[test]
fn a_stopped_cooling_keeps_what_it_has() {
    let mut problem = problem(
        vec![body(
            block([0.0; 3], [40.0; 3]),
            200.0,
            0.2,
            BodyHeat::Held(75.0),
        )],
        4.9,
    );
    problem.wind = Some(([0.0, 1.0, 0.0], 0.5));
    let stop = AtomicBool::new(false);
    let after = |lengths: f64| {
        stop.store(false, Ordering::Relaxed);
        let watch = |p: Progress| {
            if p.travel > lengths {
                stop.store(true, Ordering::Relaxed);
            }
        };
        let control = Control::none().with_cancel(&stop).with_progress(&watch);
        solve_cooling_with(&problem, &control, &Warming::default(), Compute::Cpu)
    };
    assert_eq!(after(1.0).err(), Some(FlowError::Cancelled));
    let kept = after(8.5).expect("what there is");
    assert_eq!(kept.flow.ended, Ended::Stopped);
    assert!(kept.windy);
    let held = kept.bodies[0];
    assert!((held.mean - 75.0).abs() < 0.01, "{held:?}");
    // 9600 mm² at 50 K give 5 to 40 W/(m² K).
    assert!((2.4..19.0).contains(&held.power), "{held:?}");
    assert!(off(held.power, held.air + held.radiated) < 1e-6);
    // The faces along the wind and ahead of it are cooled best.
    let heat = |face: usize| kept.faces[face].air / kept.faces[face].area;
    assert!(heat(2) > heat(3), "ahead {}, behind {}", heat(2), heat(3));
}

/// A cancel reaches every part of laying the cells out (mitcad#7063): finding
/// the bodies in them, filling them, their heat, and what the bodies' surface
/// sees.
#[test]
fn laying_a_cooling_out_stops_at_each_of_its_looks() {
    let (surface, faces) = sink([40.0, 40.0, 6.0], (3, 5.0, 20.0));
    let sink = CooledBody {
        surface,
        faces,
        conductivity: 200.0,
        emissivity: 0.9,
        heat: BodyHeat::Power(4.0),
    };
    let room = Room::new(&problem(vec![sink], 4.0), 1.0).expect("a room");
    // Laid out until its look number `after`; how often it looked.
    let laid = |after: usize| {
        let looks = AtomicUsize::new(0);
        let stop = || looks.fetch_add(1, Ordering::Relaxed) >= after;
        let made = room.warm_tank_until(&stop).map(|_| ());
        (made, looks.load(Ordering::Relaxed))
    };
    let (made, total) = laid(usize::MAX);
    assert_eq!(made, Ok(()));
    assert!(total > 20, "it looks only {total} times");
    let every = (total / 12).max(1);
    for after in (0..total).step_by(every).chain([total - 1]) {
        let (made, looks) = laid(after);
        assert_eq!(made, Err(FlowError::Cancelled), "look {after} of {total}");
        // Nothing more is done than what ends each part.
        assert!(looks <= after + 4, "{looks} looks, stopped at {after}");
    }
}

/// The whole solve ends there too, not only once its cells are laid out.
#[test]
fn a_cooling_cancelled_while_its_cells_are_laid_out_ends_there() {
    let cube = body(block([0.0; 3], [40.0; 3]), 200.0, 0.2, BodyHeat::Power(5.0));
    let problem = problem(vec![cube], 2.0);
    let room = Room::new(&problem, 1.0).expect("a room");
    let began = Instant::now();
    room.warm_tank().expect("a tank");
    let whole = began.elapsed();
    // Cancelled a tenth of the way through, three times: the computer may be
    // busy with other tests.
    let waited = [0; 3].map(|_| {
        let flag = AtomicBool::new(false);
        let (send, receive) = channel();
        std::thread::scope(|scope| {
            let set = &flag;
            let cancel = scope.spawn(move || {
                // The room is known: the cells come next.
                let _ = receive.recv_timeout(Duration::from_secs(20));
                std::thread::sleep(whole.mul_f64(0.1));
                set.store(true, Ordering::Relaxed);
                Instant::now()
            });
            let watch = |_: Progress| {
                let _ = send.send(());
            };
            let control = Control::none()
                .with_cancel(&flag)
                .with_progress(&watch)
                .with_threads(1);
            let ended = solve_cooling_with(&problem, &control, &Warming::default(), Compute::Cpu);
            let returned = Instant::now();
            assert_eq!(ended.err(), Some(FlowError::Cancelled));
            returned.saturating_duration_since(cancel.join().expect("the cancel"))
        })
    });
    let least = waited.iter().min().copied().unwrap_or(Duration::MAX);
    println!("cancelled: {waited:?} of {whole:?} to lay the cells out");
    assert!(least < whole.mul_f64(0.6), "{least:?} of {whole:?}");
}

/// Whenever the cancel comes, in the cells, the first state or the steps, the
/// solve ends within the airflow's two seconds (mitcad#7126).
#[test]
fn a_cooling_cancelled_at_any_time_ends_within_two_seconds() {
    let cube = body(block([0.0; 3], [40.0; 3]), 200.0, 0.2, BodyHeat::Power(5.0));
    let problem = problem(vec![cube], 4.0);
    // Long enough that nothing ends it but the cancel.
    let plan = Warming {
        settle: 1000.0,
        most: 3000.0,
        ..Warming::default()
    };
    for delay in [0, 1, 5, 20, 80] {
        let flag = AtomicBool::new(false);
        let (ended, waited) = std::thread::scope(|scope| {
            let cancel = scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(delay));
                let at = Instant::now();
                flag.store(true, Ordering::Relaxed);
                at
            });
            let control = Control::none().with_cancel(&flag).with_gpu(false);
            let ended = solve_cooling_with(&problem, &control, &plan, Compute::Cpu);
            let returned = Instant::now();
            let set = cancel.join().expect("the cancel");
            (ended, returned.saturating_duration_since(set))
        });
        assert!(
            waited < Duration::from_secs(2),
            "cancelled after {delay} ms, it ended {waited:?} later"
        );
        match ended {
            Err(FlowError::Cancelled) => {}
            Ok(results) => assert_eq!(results.flow.ended, Ended::Stopped),
            Err(other) => panic!("cancelled after {delay} ms, it ended with {other}"),
        }
    }
}

#[test]
fn a_cooling_that_cannot_be_solved_says_why() {
    let cube = || {
        problem(
            vec![body(
                block([0.0; 3], [40.0; 3]),
                200.0,
                0.2,
                BodyHeat::Power(5.0),
            )],
            4.0,
        )
    };
    assert!(Room::new(&cube(), 1.0).is_ok());
    type Change = Box<dyn Fn(&mut CoolingProblem)>;
    let curve = |flow: f64| OpeningKind::Fan {
        curve: vec![[0.0, 10.0], [flow, 0.0]],
        inward: true,
    };
    let open = move |kind: OpeningKind| -> Change {
        Box::new(move |p| {
            p.openings = vec![Opening {
                face: block([0.0; 3], [40.0; 3])[10..].to_vec(),
                kind: kind.clone(),
            }];
        })
    };
    let cases: [(Change, &str); 14] = [
        (Box::new(|p| p.bodies.clear()), "no body"),
        (
            Box::new(|p| p.bodies[0].heat = BodyHeat::None),
            "nothing heats",
        ),
        (Box::new(|p| p.bodies[0].conductivity = 0.0), "conductivity"),
        (Box::new(|p| p.bodies[0].emissivity = 1.2), "emissivity"),
        (
            Box::new(|p| p.bodies[0].heat = BodyHeat::Held(-300.0)),
            "absolute zero",
        ),
        (
            Box::new(|p| p.bodies[0].surface.iter_mut().for_each(|t| t.swap(0, 1))),
            "enclose a volume",
        ),
        (Box::new(|p| p.wind = Some(([1.0, 0.0, 0.0], 0.0))), "speed"),
        (Box::new(|p| p.wind = Some(([0.0; 3], 1.0))), "direction"),
        (
            Box::new(|p| p.wind = Some(([1.0, 0.0, 0.0], 150.0))),
            "sound",
        ),
        (Box::new(|p| p.down = [0.0; 3]), "fall"),
        (Box::new(|p| p.detail = Detail::Cell(9.0)), "too large"),
        (Box::new(|p| p.detail = Detail::Cell(0.01)), "too small"),
        (open(OpeningKind::Vent { open: 1.4 }), "open share"),
        (open(curve(1.0)), "blows faster"),
    ];
    for (change, words) in cases {
        let mut problem = cube();
        change(&mut problem);
        match Room::new(&problem, 1.0) {
            Err(FlowError::Setup(text)) => {
                assert!(text.contains(words), "{text:?} without {words:?}");
            }
            Err(other) => panic!("refused otherwise: {other}"),
            Ok(_) => panic!("not refused: {words}"),
        }
    }
    let small = Control::none().with_memory(1 << 20);
    assert!(matches!(
        solve_cooling_with(&cube(), &small, &SHORT, Compute::Cpu),
        Err(FlowError::Memory { .. })
    ));
    let no_gpu = Control::none().with_gpu(false);
    assert_eq!(
        solve_cooling_with(&cube(), &no_gpu, &SHORT, Compute::Gpu).err(),
        Some(FlowError::NoGpu)
    );
}
