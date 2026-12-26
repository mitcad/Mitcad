// SPDX-License-Identifier: MIT
//! The heat's steps against exact solutions and published cases (mitcad#6431):
//! conduction, a body in a cavity, a plate in a wind, fans and vents.

use mitcad_flow::backend::Heat;
use mitcad_flow::cpu::Cpu;
use mitcad_flow::heat::{Part, Push, WarmLayout, WarmSide, WarmTank};
use mitcad_flow::openings::Place;
use mitcad_flow::tank::{Layout, Side, Start};

use crate::common::{Body, block, empty, off, single};

const SHUT: [WarmSide; 2] = [WarmSide::Insulated, WarmSide::Insulated];
const ROUND: [WarmSide; 2] = [WarmSide::Periodic, WarmSide::Periodic];

/// A tank of a layout whose air is `alpha` to heat and rises along `lift`.
struct Case<'a> {
    layout: Layout<'a>,
    bodies: Vec<Body>,
    parts: Vec<Part>,
    places: Vec<Place>,
    sides: [[WarmSide; 2]; 3],
    alpha: f64,
    lift: [f64; 3],
}

impl Case<'_> {
    fn tank(self) -> WarmTank {
        WarmTank::new(WarmLayout {
            layout: self.layout,
            bodies: &self.bodies,
            parts: self.parts,
            places: self.places,
            sides: self.sides,
            alpha: self.alpha,
            lift: self.lift,
            ambient: 293.15,
        })
        .expect("a tank")
    }
}

/// Steps with the bodies moved to their balance every so often.
fn run(cpu: &mut Cpu<'_>, tank: &WarmTank, steps: usize, every: usize) {
    use mitcad_flow::Backend;
    let pushes: Vec<Push> = tank.zones.iter().map(|zone| zone.push).collect();
    for _ in 0..steps.div_ceil(every) {
        cpu.run(every, false, &mut Vec::new()).expect("steps");
        let given = cpu.exchanged().expect("the heat");
        let shifts = tank.shifts(&tank.balances(&given));
        cpu.adjust(&shifts, &pushes).expect("a shift");
    }
}

fn still() -> [Side; 2] {
    [Side::still(), Side::still()]
}

fn round() -> [Side; 2] {
    [Side::Periodic, Side::Periodic]
}

/// A slab between two walls, its faces between the cells' middles: the
/// resistances add up, and the temperature is a straight line on either side.
#[test]
fn heat_crosses_a_slab_as_its_resistances_add_up() {
    const N: usize = 12;
    let (low, high, ratio) = (4.3, 8.1, 0.05);
    let tank = Case {
        layout: single(
            [4, N, 4],
            [round(), still(), round()],
            0.1,
            &empty,
            Start::Uniform([0.0; 3]),
        ),
        bodies: vec![block([-3.0, low, -3.0], [7.0, high, 7.0])],
        parts: vec![Part {
            ratio,
            source: 0.0,
            held: None,
        }],
        places: Vec::new(),
        sides: [ROUND, [WarmSide::Held(10.0), WarmSide::Held(20.0)], ROUND],
        alpha: 0.1,
        lift: [0.0; 3],
    }
    .tank();
    let mut cpu = Cpu::warm(&tank, 1);
    run(&mut cpu, &tank, 3000, 10);
    let warm = cpu.warm_now(0).expect("temperatures");
    let whole = low + (high - low) * ratio + (N as f64 - high);
    let slope = 10.0 / whole;
    for y in 0..N {
        let at = y as f64 + 0.5;
        let exact = if at < low {
            10.0 + slope * at
        } else if at > high {
            20.0 - slope * (N as f64 - at)
        } else {
            10.0 + slope * (low + ratio * (at - low))
        };
        let found = f64::from(warm[4 * y]);
        assert!((found - exact).abs() < 0.01, "row {y}: {found} for {exact}");
    }
}

/// Heat made in a body leaves by the only wall that takes it, through a finer
/// box and with the air turning: none is lost or made on the way.
#[test]
fn heat_is_kept_from_a_body_through_a_finer_box_to_a_wall() {
    const N: usize = 12;
    let source = 2.0;
    let tank = Case {
        layout: Layout {
            boxes: vec![([3, 3, 3], [9, 9, 9])],
            ..single(
                [N; 3],
                [still(), still(), still()],
                0.07,
                &empty,
                Start::Uniform([0.0; 3]),
            )
        },
        bodies: vec![block([4.9, 4.7, 4.8], [7.2, 7.1, 7.3])],
        parts: vec![Part {
            ratio: 0.01,
            source,
            held: None,
        }],
        places: Vec::new(),
        sides: [SHUT, [WarmSide::Held(0.0), WarmSide::Insulated], SHUT],
        alpha: 0.1,
        lift: [2e-4, 0.0, 0.0],
    }
    .tank();
    let mut cpu = Cpu::warm(&tank, 1);
    run(&mut cpu, &tank, 7000, 5);
    let body = tank.balances(&cpu.exchanged().expect("the heat"))[0];
    assert!(off(body.air, source) < 0.005, "{body:?}");
    let warm = cpu.warm_now(0).expect("temperatures");
    let mut taken = 0.0;
    for z in 0..N {
        for x in 0..N {
            // The outer cells' diffusivity is half the finest ones', and they
            // hold eight of these, over twice their time.
            taken += 2.0 * 0.05 * f64::from(warm[x + N * N * z]);
        }
    }
    let taken = taken * 8.0 / 2.0;
    println!("{taken:.4} of {source} at the wall");
    assert!(off(taken, source) < 0.01, "{taken}");
    let moving = mitcad_flow::Backend::now(&mut cpu, 0).expect("a flow");
    assert!(moving.iter().any(|m| m[1].abs() > 1e-4), "the air is still");
}

/// The mean Nusselt number of a square of air of `n` cells a side, warm on its
/// left and cold on its right, at a Prandtl number of 0.71; `body`: a square half
/// as wide in its middle with this conductivity over the air's.
pub fn cavity(n: usize, rayleigh: f64, body: Option<f64>) -> f64 {
    let prandtl = 0.71f64;
    let side = n as f64;
    // At most 0.1 cells squared a step are stable with room.
    let speed = 0.1 * ((rayleigh * prandtl).sqrt() / side).min(1.0);
    let alpha = speed * side / (rayleigh * prandtl).sqrt();
    let bodies = body.map(|_| {
        block(
            [0.25 * side, 0.25 * side, -5.0],
            [0.75 * side, 0.75 * side, 6.0],
        )
    });
    let tank = Case {
        layout: single(
            [n, n, 1],
            [still(), still(), round()],
            prandtl * alpha,
            &empty,
            Start::Uniform([0.0; 3]),
        ),
        parts: body
            .iter()
            .map(|conductivity| Part {
                ratio: 1.0 / conductivity,
                source: 0.0,
                held: None,
            })
            .collect(),
        bodies: bodies.into_iter().collect(),
        places: Vec::new(),
        sides: [[WarmSide::Held(0.5), WarmSide::Held(-0.5)], SHUT, ROUND],
        alpha,
        lift: [0.0, speed * speed / side, 0.0],
    }
    .tank();
    let mut cpu = Cpu::warm(&tank, 1);
    let part = ((0.01 * side * side / alpha) as usize).max(100);
    // The heat swings as the air begins to turn, and at a turning point it holds
    // still for a while: it has settled when it held over half a swing.
    let mut held = 0;
    let mut kept = f64::INFINITY;
    for _ in 0..80 {
        run(&mut cpu, &tank, part, 10);
        let warm = cpu.warm_now(0).expect("temperatures");
        let (mut into, mut out) = (0.0, 0.0);
        for y in 0..n {
            into += 2.0 * (0.5 - f64::from(warm[n * y]));
            out += 2.0 * (0.5 + f64::from(warm[n * y + n - 1]));
        }
        if off(into, kept) < 0.0005 {
            held += 1;
        } else {
            held = 0;
            kept = into;
        }
        if held >= 7 && off(into, out) < 0.002 {
            return into;
        }
    }
    panic!("the cavity did not settle at {kept}");
}

/// De Vahl Davis, "Natural convection of air in a square cavity: a bench mark
/// numerical solution", Int. J. Numer. Methods Fluids 3 (1983) 249-264: 2.243
/// at a Rayleigh number of 10,000.
#[test]
fn a_cavity_warm_on_one_side_passes_the_published_heat() {
    let found = cavity(40, 1e4, None);
    println!("Ra 1e4, 40 cells: Nu {found:.3} for 2.243");
    assert!(off(found, 2.243) < 0.01, "{found}");
}

/// House, Beckermann and Smith, "Effect of a centered conducting body on
/// natural convection heat transfer in an enclosure", Numer. Heat Transfer A 18
/// (1990) 213-225: 4.32 at a Rayleigh number of 100,000 with a body five
/// times as conductive as the air.
#[test]
fn a_conducting_body_in_the_cavity_passes_the_published_heat() {
    let found = cavity(40, 1e5, Some(5.0));
    println!("Ra 1e5, body 5, 40 cells: Nu {found:.3} for 4.32");
    assert!(off(found, 4.32) < 0.02, "{found}");
}

/// The largest difference of the heat a warm plate gives a wind along it from
/// Pohlhausen's `0.332 Re^1/2 Pr^1/3` (Z. Angew. Math. Mech. 1 (1921) 115-121),
/// over the part of the plate from `from` to `to` cells.
pub fn plate(cells: [usize; 2], nu: f64, from: usize, to: usize) -> f64 {
    let (u, prandtl) = (0.08, 0.71f64);
    let alpha = nu / prandtl;
    let wind = [u, 0.0, 0.0];
    let tank = Case {
        layout: single(
            [cells[0], cells[1], 1],
            [
                [Side::Far(wind), Side::Outlet],
                [Side::still(), Side::Far(wind)],
                round(),
            ],
            nu,
            &empty,
            Start::Uniform(wind),
        ),
        bodies: Vec::new(),
        parts: Vec::new(),
        places: Vec::new(),
        sides: [
            [WarmSide::Open; 2],
            [WarmSide::Held(1.0), WarmSide::Open],
            ROUND,
        ],
        alpha,
        lift: [0.0; 3],
    }
    .tank();
    let mut cpu = Cpu::warm(&tank, 1);
    let steps = (4.0 * cells[0] as f64 / u) as usize;
    mitcad_flow::Backend::run(&mut cpu, steps, false, &mut Vec::new()).expect("steps");
    let warm = cpu.warm_now(0).expect("temperatures");
    (from..to)
        .map(|x| {
            let along = x as f64 + 0.5;
            let nusselt = 2.0 * (1.0 - f64::from(warm[x])) * along;
            let expected = 0.332 * (u * along / nu).sqrt() * prandtl.cbrt();
            off(nusselt, expected)
        })
        .fold(0.0, f64::max)
}

#[test]
fn a_plate_in_a_wind_gives_the_heat_of_its_correlation() {
    let off = plate([96, 36], 0.01, 40, 72);
    println!("Re 320 to 580: {:.1} % off", 100.0 * off);
    assert!(off < 0.1, "{off}");
}

/// Two slabs across a channel, both opened: one pushes the air, the other slows
/// it. The air goes where they are even.
#[test]
fn a_fan_and_a_vent_meet_where_they_are_even() {
    const N: usize = 24;
    let slab = |x: f64| block([x, -5.0, -5.0], [x + 2.0, 9.0, 9.0]);
    let bodies = vec![slab(4.0), slab(14.0)];
    // The two triangles of the face toward +X.
    let place = |body: &Body| Place::of(body[10..].to_vec(), &bodies).expect("a place");
    let places: Vec<Place> = bodies.iter().map(place).collect();
    // A vector over its own length: 1 but for the last bit.
    let [x, y, z] = places[0].normal;
    assert!(off(x, 1.0) < 1e-12 && y == 0.0 && z == 0.0, "{x} {y} {z}");
    let mut tank = Case {
        layout: single(
            [N, 4, 4],
            [round(), round(), round()],
            0.05,
            &empty,
            Start::Uniform([0.0; 3]),
        ),
        parts: vec![
            Part {
                ratio: 0.01,
                source: 0.0,
                held: None,
            };
            2
        ],
        bodies: bodies.clone(),
        places,
        sides: [ROUND; 3],
        alpha: 0.05,
        lift: [0.0; 3],
    }
    .tank();
    assert_eq!(tank.counts, [0, 0], "the slabs are open");
    let (force, resistance) = (0.0025_f64, 1.0_f64);
    tank.zones[0].push.along = [force as f32, 0.0, 0.0];
    tank.zones[1].push.resistance = resistance as f32;
    let mut cpu = Cpu::warm(&tank, 1);
    mitcad_flow::Backend::run(&mut cpu, 3000, false, &mut Vec::new()).expect("steps");
    let expected = (force / resistance).sqrt();
    for (zone, air) in tank.zones.iter().zip(cpu.zone_air().expect("the air")) {
        assert_eq!(zone.cells.len(), air.len());
        // Two layers of the channel's 4 by 4 cells, none of those around it.
        assert_eq!(zone.cells.len(), 32);
        for value in air {
            let speed = f64::from(value[0]);
            // The air is up to 1.5 % denser before the vent than behind it.
            assert!(off(speed, expected) < 0.02, "{speed} for {expected}");
        }
    }
}
