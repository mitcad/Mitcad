// SPDX-License-Identifier: MIT
//! The air inside, damping material and walls against closed forms (C1 to
//! C3).

use std::f64::consts::{PI, TAU};

use mitcad_acoustics::{
    Absorber, Air, AirMesh, BoxModel, Cavity, CavityDriver, CavityInput, Chamber, ChamberLosses,
    Channel, Complex, Control, Driver, MountedDriver, Mouth, Mover, Opening, Port, PortEnd, Side,
    Space, Vector, WallMode, Walls, Wiring, air_modes, decibels,
};

use crate::drivers::woofer;
use crate::meshes::{block, near, sheet};

const J: Complex = Complex::new(0.0, 1.0);

/// The driver's faces and those at the other end.
const CONE: u32 = 1;
const END: u32 = 2;

#[test]
fn a_rigid_box_has_its_standing_waves() {
    // f = c/2 √((l/a)² + (m/b)² + (n/d)²); 857.5 Hz comes twice.
    let size = [0.2, 0.3, 0.4];
    let mesh = block(size, [4, 6, 8], &|_| Some(0), &|_, _| 0);
    let found = air_modes(&mesh, &Air::default(), 1_200.0, &Control::none()).expect("waves");
    let mut wanted = Vec::new();
    for l in 0..4 {
        for m in 0..5 {
            for n in 0..6 {
                let parts = [l, m, n].into_iter().zip(size);
                let square: f64 = parts.map(|(l, a)| (f64::from(l) / a).powi(2)).sum();
                wanted.push(343.0 / 2.0 * square.sqrt());
            }
        }
    }
    wanted.sort_by(f64::total_cmp);
    assert!(near(wanted[1], 428.75, 1e-12));
    // The still air, then the first ten and every other one below.
    let below = wanted.iter().filter(|f| **f < 1_200.0).count();
    assert!(below > 10);
    assert_eq!(found.frequencies.len(), below);
    assert_eq!(found.frequencies[0], 0.0);
    for (found, wanted) in found.frequencies.iter().zip(&wanted).skip(1) {
        assert!(near(*found, *wanted, 0.003), "{found} Hz for {wanted} Hz");
    }
    // The first wave stands along the longest side: cos(πz/d), with a mean
    // square of 1.
    for (node, value) in mesh.nodes.iter().zip(&found.shapes[1]) {
        let wanted = 2f64.sqrt() * (PI * node[2] / 0.4).cos();
        assert!((value.abs() - wanted.abs()).abs() < 0.01);
    }
}

/// A tube of 0.1 × 0.1 m along z with a cone over all of its lower end.
fn tube(length: f64, cells: usize, region: &dyn Fn(Vector) -> Option<u32>) -> AirMesh {
    block(
        [0.1, 0.1, length],
        [2, 2, cells],
        region,
        &|middle, axis| match axis {
            2 if middle[2] < 0.5 * length => CONE,
            2 => END,
            _ => 0,
        },
    )
}

/// The cone of the tests: its area is the tube's.
fn cone() -> Driver {
    Driver {
        sd: 0.01,
        ..woofer()
    }
}

/// One that nothing moves.
fn held() -> Driver {
    Driver {
        mms: 100.0,
        cms: 1e-9,
        ..cone()
    }
}

fn input(mesh: AirMesh, driver: Driver, highest: f64) -> CavityInput {
    CavityInput {
        air: Air::default(),
        mesh,
        absorbers: Vec::new(),
        drivers: vec![CavityDriver {
            driver,
            groups: vec![CONE],
            direction: [0.0, 0.0, -1.0],
            outside: true,
            reversed: false,
            frame: Vec::new(),
        }],
        radiators: Vec::new(),
        mouths: Vec::new(),
        channels: vec![Channel {
            wiring: Wiring::Driver(0),
            source_resistance: 0.0,
        }],
        walls: None,
        panels: Vec::new(),
        highest,
        air_loss: 0.0,
        space: Space::Half,
        distance: 1.0,
    }
}

/// The place between two others where a falling function is nothing.
fn root(mut low: f64, mut high: f64, of: impl Fn(f64) -> f64) -> f64 {
    assert!(of(low) > 0.0 && of(high) < 0.0);
    for _ in 0..80 {
        let middle = 0.5 * (low + high);
        if of(middle) > 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    low
}

#[test]
fn a_tube_with_an_open_end_has_its_tuning() {
    // Closed at z = 0, the air's mass past the open end as a length e:
    // k tan(k L) = 1 / e.
    let (length, end, highest) = (0.3, 0.02, 1_600.0);
    let mut input = input(tube(length, 10, &|_| Some(0)), held(), highest);
    input.mouths.push(Mouth {
        groups: vec![END],
        end: PortEnd::Length(end),
        quality: None,
    });
    let cavity = Cavity::new(input, &Control::none()).expect("a cavity");
    let mut wanted = Vec::new();
    for wave in 0..6 {
        let from = PI * f64::from(wave) / length;
        let k = root(from + 1e-9, from + 0.5 * PI / length - 1e-9, |k| {
            1.0 / end - k * (k * length).tan()
        });
        wanted.push(k * 343.0 / TAU);
    }
    wanted.retain(|f| *f < highest);
    let open = cavity.open_modes();
    let found: Vec<f64> = open
        .iter()
        .map(|mode| mode.frequency)
        .filter(|f| *f < highest)
        .collect();
    assert_eq!(found.len(), wanted.len(), "{found:?} for {wanted:?}");
    for (found, wanted) in found.iter().zip(&wanted) {
        assert!(near(*found, *wanted, 0.002), "{found} Hz for {wanted} Hz");
    }
    // Only the quarter wave has about one pressure all along the tube.
    assert!(open[0].tuning && !open[1].tuning);
    // The cone meets each wave along the tube with its largest pressure.
    let (waves, meetings) = cavity.standing_waves();
    assert!(near(waves.frequencies[1], 343.0 / (2.0 * length), 1e-3));
    assert!(near(meetings[1].drivers[0].abs(), 1.0, 1e-3));
    assert!(near(meetings[1].mouths[0].abs(), 1.0, 1e-3));
}

/// Two chambers of 8 L, a driver in the first, a port of 50 × 50 mm between
/// them and one of `wide` cells of 50 mm out of the second, both 200 mm long:
/// the air as one mesh, and the circuit.
fn two_chambers(wide: usize) -> (CavityInput, BoxModel) {
    let air = move |p: Vector| {
        let within = |cells: usize| {
            let end = 0.05 + 0.05 * cells as f64;
            [p[0], p[1]].iter().all(|v| *v > 0.05 && *v < end)
        };
        let open = match p[2] {
            z if z < 0.2 => true,
            z if z < 0.4 => within(1),
            z if z < 0.6 => true,
            _ => within(wide),
        };
        open.then_some(0)
    };
    let group = |p: Vector, axis: usize| match axis {
        2 if p[2] < 1e-6 && [p[0], p[1]].iter().all(|v| (v - 0.1).abs() < 0.05) => CONE,
        2 if p[2] > 0.8 - 1e-6 => END,
        _ => 0,
    };
    let mut mesh = block([0.2, 0.2, 0.8], [4, 4, 16], &air, &group);
    let depth = |tet: &[u32; 10]| {
        tet[..4]
            .iter()
            .map(|n| mesh.nodes[*n as usize][2])
            .sum::<f64>()
    };
    mesh.chambers = mesh
        .tets
        .iter()
        .map(|tet| u32::from(depth(tet) > 4.0 * 0.4))
        .collect();
    let mut input = input(mesh, held(), 700.0);
    input.mouths.push(Mouth {
        groups: vec![END],
        end: PortEnd::Flanged,
        quality: Some(5.0),
    });
    let mut model = BoxModel::new(Air::default());
    // Half of a port's own air counts at each of its ends.
    let outer = (0.05 * wide as f64).powi(2);
    let (of_inner, of_outer) = (0.5 * 0.2 * 0.0025, 0.5 * 0.2 * outer);
    for of_ports in [of_inner, of_inner + of_outer] {
        model.chambers.push(Chamber {
            volume: 0.008 + of_ports,
            losses: ChamberLosses::NONE,
            filling: None,
        });
    }
    let port = |from: usize, to: Side, area: f64| Port {
        from: Side::Chamber(from),
        to,
        area,
        length: 0.2,
        ends: [PortEnd::Free, PortEnd::Flanged],
        count: 1,
        quality: None,
    };
    model.ports = vec![
        port(0, Side::Chamber(1), 0.0025),
        port(1, Side::Outside, outer),
    ];
    model.drivers.push(MountedDriver {
        driver: held(),
        front: Side::Outside,
        rear: Side::Chamber(0),
        reversed: false,
    });
    model.channels = input.channels.clone();
    (input, model)
}

#[test]
fn a_port_between_two_chambers_is_a_tuning_and_no_standing_wave() {
    // With equal ports the resonance through the inner one is the higher one
    // of the two, with a wide outer port the lower.
    for wide in [1, 2] {
        let (input, mut model) = two_chambers(wide);
        let cavity = Cavity::new(input, &Control::none()).expect("a cavity");
        let wanted = model.tunings();
        let found: Vec<_> = cavity.open_modes().iter().filter(|m| m.tuning).collect();
        assert_eq!((found.len(), wanted.len()), (2, 2), "{found:?}");
        let mut outer = 0.0;
        for (found, wanted) in found.iter().zip(&wanted) {
            let (one, other) = (found.frequency, wanted.frequency);
            assert!(near(one, other, 0.05), "{one} Hz for {other} Hz");
            let through = match wanted.mover {
                Mover::Port(0) => Opening::Chambers([0, 1]),
                _ => {
                    outer = other;
                    Opening::Mouth(0)
                }
            };
            assert_eq!(found.through, through, "{one} Hz");
        }
        assert_eq!(wanted[wide - 1].mover, Mover::Port(1), "{wanted:?}");
        // The still air, then nothing up to the waves in the ports: with the
        // outer mouth closed the inner port's resonance is at about 88 Hz.
        let (waves, _) = cavity.standing_waves();
        assert!(waves.frequencies.len() > 1 && waves.frequencies[1] > 300.0);

        // The outer port's Q counts at its own tuning: there its air moves as
        // fast as the circuit's, whose losses count at the chamber's
        // resonance with both its ports.
        let mass = |port: &Port| {
            let ends = port.ends.map(|end| end.added(port.area));
            1.204 * (port.length + ends[0] + ends[1]) / port.area
        };
        let stiffness = 1.204 * 343.0 * 343.0 / model.chambers[1].volume;
        let masses = [mass(&model.ports[0]), mass(&model.ports[1])];
        let of_chamber = (stiffness * (1.0 / masses[0] + 1.0 / masses[1])).sqrt();
        model.ports[1].quality = Some(5.0 * of_chamber / (TAU * outer));
        let around: Vec<f64> = (0..=60)
            .map(|step| outer * (0.85 + 0.005 * f64::from(step)))
            .collect();
        let largest = |speeds: &[Complex]| speeds.iter().map(|v| v.norm()).fold(0.0, f64::max);
        let solid = cavity
            .respond(&around, &Control::none())
            .expect("a response");
        let circuit = model.respond(&around).expect("a response");
        let found = largest(&solid.channels[0].mouth_speed[0]);
        let wanted = largest(&circuit.channels[0].port_speed[1]);
        assert!(near(found, wanted, 0.15), "{found} m/s for {wanted} m/s");
    }
}

/// Miki's fluid from his paper's own coefficients (1990, equations 34 to
/// 37): the characteristic impedance and the wave number.
fn miki(resistivity: f64, frequency: f64) -> (Complex, Complex) {
    let x = frequency / resistivity;
    let impedance = Complex::new(1.0 + 0.070 * x.powf(-0.632), -0.107 * x.powf(-0.632));
    let number = Complex::new(1.0 + 0.109 * x.powf(-0.618), -0.160 * x.powf(-0.618));
    (
        impedance * (1.204 * 343.0),
        number * (TAU * frequency / 343.0),
    )
}

#[test]
fn damping_material_in_a_tube_is_its_transfer() {
    // A cone at one end of a tube, `thick` of wool or felt at the other: the
    // waves in both are plane, so the impedance goes through as on a line.
    let (length, thick, highest) = (0.6, 0.15, 1_000.0);
    let driver = cone();
    let frequencies = [
        40.0, 85.0, 121.0, 172.0, 260.0, 348.0, 495.0, 704.0, 1_000.0,
    ];
    for resistivity in [5_000.0, 30_000.0] {
        let filled = |middle: Vector| Some(u32::from(middle[2] > length - thick));
        let mut input = input(tube(length, 24, &filled), driver, highest);
        input.absorbers.push(Absorber {
            region: 1,
            flow_resistivity: resistivity,
        });
        let nodes = input.mesh.nodes.clone();
        let cavity = Cavity::new(input, &Control::none()).expect("a cavity");
        let response = cavity
            .respond(&frequencies, &Control::none())
            .expect("a response");
        let channel = &response.channels[0];
        for (at, frequency) in frequencies.iter().enumerate() {
            let w = TAU * frequency;
            let (of_wool, number) = miki(resistivity, *frequency);
            let (sine, cosine) = ((number * thick).sin(), (number * thick).cos());
            let wool = -J * of_wool * cosine / sine;
            let plain = 1.204 * 343.0;
            let tangent = (w / 343.0 * (length - thick)).tan();
            let load = (wool + J * plain * tangent) / (wool * J * tangent + plain) * plain;
            // The cone's own mass is the sheet's less the air on the face
            // the mesh has: 8/3 ρ a³.
            let radius = (driver.sd / PI).sqrt();
            let mass = driver.mms - 8.0 / 3.0 * 1.204 * radius.powi(3);
            let forces = J * (w * mass) + driver.rms + 1.0 / (J * w * driver.cms);
            let forces = forces + load * driver.sd;
            let speed = driver.bl / (forces * driver.re + driver.bl * driver.bl);
            let found = channel.driver_speed[0][at];
            assert!(
                (found - speed).norm() < 0.01 * speed.norm(),
                "{resistivity} at {frequency} Hz: a speed of {found} for {speed}"
            );
            // The pressure before the cone, which moves out of the tube.
            let pressure = cavity.pressure(channel, at);
            let wanted = -load * speed;
            for (node, found) in nodes.iter().zip(&pressure) {
                assert!(
                    node[2] > 0.0 || (found - wanted).norm() < 0.02 * wanted.norm(),
                    "{resistivity} at {frequency} Hz: {found} Pa for {wanted}"
                );
            }
        }
    }
}

/// The input with a wall on the tube's or box's far end.
fn walled(
    mut input: CavityInput,
    (mut walls, shape): (Walls, Vec<Vector>),
    mode: [f64; 2],
) -> CavityInput {
    let [frequency, mass] = mode;
    walls.modes.push(WallMode {
        frequency,
        mass,
        loss: 0.0,
        shape,
    });
    input.walls = Some(walls);
    input.panels = vec![vec![END]];
    input.air_loss = 1e-5;
    input
}

/// Where the wall moves the most, looked for within 2 % of `about`.
fn peak(cavity: &Cavity, about: f64) -> (f64, Complex, f64) {
    let looked: Vec<f64> = (0..=200)
        .map(|step| about * (0.98 + 0.0002 * f64::from(step)))
        .collect();
    let response = cavity
        .respond(&looked, &Control::none())
        .expect("a response");
    let channel = &response.channels[0];
    let speeds = &channel.wall_speed[0];
    let most = (0..looked.len())
        .max_by(|a, b| speeds[*a].norm().total_cmp(&speeds[*b].norm()))
        .expect("a peak");
    (looked[most], speeds[most], channel.panel_speed[0][most])
}

#[test]
fn a_supported_panel_on_a_box_of_air_has_the_closed_form() {
    // A simply supported panel, sin(πx/a) sin(πy/b), over a box of depth d.
    // The air's pressure on it is a series of cos(mπx/a) cos(nπy/b), each
    // with coth(γ d) / γ, γ² = (mπ/a)² + (nπ/b)² − k², so that
    // m (ω₀² − ω²) = ρ ω² Σ I² / N · coth(γ d) / γ
    // with I = ∫∫ sin sin cos cos and N = ∫∫ cos² cos².
    let (a, b, d) = (0.2, 0.3, 0.15);
    let alone = 120.0;
    // 2 kg/m² of panel: a quarter of its mass moves with the mode.
    let mass = 2.0 * a * b / 4.0;
    let mesh = block([a, b, d], [6, 8, 4], &|_| Some(0), &|middle, axis| {
        match axis {
            2 if middle[2] > 0.5 * d => END,
            // A cone of 0.1 × 0.075 m in a corner of the back.
            2 if middle[0] < 0.1 && middle[1] < 0.075 => CONE,
            _ => 0,
        }
    });
    let shape = |x: f64, y: f64| (PI * x / a).sin() * (PI * y / b).sin();
    let wall = sheet([a, b], [48, 72], d, &shape);
    let driver = Driver {
        sd: 0.0075,
        ..held()
    };
    let input = input(mesh, driver, 600.0);
    let cavity =
        Cavity::new(walled(input, wall, [alone, mass]), &Control::none()).expect("a cavity");
    let wanted = root(alone, 1_000.0, |f| {
        let w = TAU * f;
        let mut air = 0.0;
        for m in (0..40).step_by(2) {
            for n in (0..40).step_by(2) {
                let (m, n) = (f64::from(m), f64::from(n));
                let along = |m: f64, a: f64| 2.0 * a / (PI * (1.0 - m * m));
                let half = |m: f64| if m == 0.0 { 1.0 } else { 0.5 };
                let met = along(m, a) * along(n, b);
                let square = (m * PI / a).powi(2) + (n * PI / b).powi(2) - (w / 343.0).powi(2);
                let g = square.abs().sqrt();
                let deep = if square > 0.0 {
                    1.0 / ((g * d).tanh() * g)
                } else {
                    -1.0 / ((g * d).tan() * g)
                };
                air += met * met / (a * b * half(m) * half(n)) * deep;
            }
        }
        mass * ((TAU * alone).powi(2) - w * w) - 1.204 * w * w * air
    });
    assert!(wanted > 1.15 * alone, "{wanted}");
    let (found, speed, of_panel) = peak(&cavity, wanted);
    // The goal is 2 %.
    assert!(near(found, wanted, 0.004), "{found} Hz for {wanted} Hz");
    // The root mean square of sin sin is a half.
    assert!(near(of_panel, 0.5 * speed.norm(), 0.01));
}

#[test]
fn a_box_in_the_bass_is_the_circuit_of_box_response() {
    let mesh = block([0.2, 0.3, 0.4], [4, 6, 8], &|_| Some(0), &|p, axis| {
        let cone =
            axis == 2 && p[2] < 0.2 && (p[0] - 0.1).abs() < 0.05 && (p[1] - 0.15).abs() < 0.05;
        if cone { CONE } else { 0 }
    });
    let cavity = Cavity::new(input(mesh, cone(), 300.0), &Control::none()).expect("a cavity");
    let frequencies = [20.0, 30.0, 40.0];
    let found = cavity
        .respond(&frequencies, &Control::none())
        .expect("a response");
    let mut model = BoxModel::new(Air::default());
    model.chambers.push(Chamber {
        volume: 0.024,
        losses: ChamberLosses::NONE,
        filling: None,
    });
    model.drivers.push(MountedDriver {
        driver: cone(),
        front: Side::Outside,
        rear: Side::Chamber(0),
        reversed: false,
    });
    model.channels = vec![Channel {
        wiring: Wiring::Driver(0),
        source_resistance: 0.0,
    }];
    let circuit = model.respond(&frequencies).expect("a response");
    for (at, frequency) in frequencies.iter().enumerate() {
        let (a, b) = (&found.channels[0], &circuit.channels[0]);
        let apart = decibels((a.pressure[at] / b.pressure[at]).norm());
        assert!(apart.abs() < 0.1, "{frequency} Hz: {apart} dB");
        let apart = (a.impedance[at] / b.impedance[at] - 1.0).norm();
        assert!(apart < 0.03, "{frequency} Hz: {apart}");
    }
}

#[test]
fn a_driver_closed_at_its_back_leaves_the_air_alone() {
    // A second driver in the box's lid, closed at its back: alone it does
    // what the circuit says of it, and the first one's cone stays still.
    let mut input = input(tube(0.3, 6, &|_| Some(0)), cone(), 1_000.0);
    input.drivers.push(CavityDriver {
        groups: Vec::new(),
        ..input.drivers[0].clone()
    });
    input.channels.push(Channel {
        wiring: Wiring::Driver(1),
        source_resistance: 0.0,
    });
    let cavity = Cavity::new(input, &Control::none()).expect("a cavity");
    // 570 Hz: about the tube's first standing wave.
    let frequencies = [50.0, 570.0];
    let found = cavity
        .respond(&frequencies, &Control::none())
        .expect("a response");
    let mut model = BoxModel::new(Air::default());
    model.drivers.push(MountedDriver {
        driver: cone(),
        front: Side::Outside,
        rear: Side::Closed,
        reversed: false,
    });
    model.channels = vec![Channel {
        wiring: Wiring::Driver(0),
        source_resistance: 0.0,
    }];
    let circuit = model.respond(&frequencies).expect("a response");
    for (at, frequency) in frequencies.iter().enumerate() {
        let (own, alone) = (&found.channels[1], &circuit.channels[0]);
        let apart = (own.pressure[at] / alone.pressure[at] - 1.0).norm();
        assert!(apart < 1e-6, "{frequency} Hz: {apart}");
        assert!(own.driver_speed[0][at].norm() < 1e-9 * own.driver_speed[1][at].norm());
    }
    let (_, meetings) = cavity.standing_waves();
    assert!(meetings.iter().all(|meeting| meeting.drivers[1] == 0.0));
}

#[test]
fn the_driver_pushes_its_frame_back() {
    // A cone of 0.5 kg on a free wall of 1 kg: what one gets of movement
    // the other gets the other way, but for the 4 g of air between them.
    let driver = Driver { mms: 0.5, ..cone() };
    let mut input = input(tube(0.3, 6, &|_| Some(0)), driver, 200.0);
    input.drivers[0].frame = vec![[0.05, 0.05, 0.3]];
    let wall = sheet([0.1, 0.1], [2, 2], 0.3, &|_, _| 1.0);
    let cavity = Cavity::new(walled(input, wall, [0.5, 1.0]), &Control::none()).expect("a cavity");
    let response = cavity
        .respond(&[100.0], &Control::none())
        .expect("a response");
    let channel = &response.channels[0];
    let ratio = channel.wall_speed[0][0] / channel.driver_speed[0][0];
    // The cone goes along −z on its own axis, so both speeds count alike.
    assert!((ratio - 0.5).norm() < 0.02, "{ratio}");
    let motion = cavity.wall_motion(channel, 0);
    assert!((motion[0][2] - channel.wall_speed[0][0]).norm() < 1e-12);
    assert_eq!(
        channel.liveliest_panel().map(|(panel, at, _)| (panel, at)),
        Some((0, 0))
    );
}

#[test]
fn what_cannot_be_calculated_is_said() {
    // A cone much larger than its faces, a frequency over the highest, a
    // panel's groups that lie on no wall, a stop.
    let mesh = || tube(0.3, 4, &|_| Some(0));
    let large = Driver { sd: 0.05, ..cone() };
    assert!(Cavity::new(input(mesh(), large, 300.0), &Control::none()).is_err());
    let cavity = Cavity::new(input(mesh(), cone(), 300.0), &Control::none()).expect("a cavity");
    assert!(cavity.respond(&[301.0], &Control::none()).is_err());
    let away = sheet([0.1, 0.1], [2, 2], 0.9, &|_, _| 1.0);
    let astray = walled(input(mesh(), cone(), 300.0), away, [100.0, 0.1]);
    assert!(Cavity::new(astray, &Control::none()).is_err());
    let stop = std::sync::atomic::AtomicBool::new(true);
    let control = Control::none().with_cancel(&stop);
    let stopped = Cavity::new(input(mesh(), cone(), 300.0), &control).err();
    assert_eq!(stopped, Some(mitcad_acoustics::AcousticsError::Cancelled));
}
