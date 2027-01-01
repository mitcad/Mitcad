// SPDX-License-Identifier: MIT
//! Blades built from a known chord, twist and section, read back off their
//! triangles; and what is no propeller refused in words.

use std::f64::consts::PI;

use mitcad_airfoil::Outline;
use mitcad_airfoil::outline::{PLACES, place};
use mitcad_propeller::{
    Axis, BladeReading, Control, Operation, PropellerError, ReadOptions, RotorUse, blade_loads,
    read_blades,
};
use mitcad_vec3::{self as v3, Vec3};

use super::support::{Mesh, Modelled, air, rpm};

const Z: Axis = Axis {
    origin: [0.0; 3],
    direction: [0.0, 0.0, 2.0],
};

/// A 254 mm propeller with 150 mm pitch, its chord widest at half radius.
fn modelled() -> Modelled {
    Modelled {
        blades: 2,
        radius: 127.0,
        hub: 14.0,
        bore: 4.0,
        chord: |r| 12.0 + 14.0 * (PI * (r / 127.0).min(1.0)).sin(),
        twist: |r| (150.0 / (2.0 * PI * r)).atan(),
        section: Outline::naca4(0.04, 0.4, 0.12),
        ahead: true,
        up: true,
    }
}

fn read(mesh: &Mesh, options: &ReadOptions) -> Result<BladeReading, PropellerError> {
    read_blades(&mesh.points, &mesh.triangles, options, &Control::none())
}

fn about(axis: Axis) -> ReadOptions {
    ReadOptions {
        axis: Some(axis),
        ..ReadOptions::default()
    }
}

fn why(result: Result<BladeReading, PropellerError>) -> String {
    match result {
        Err(PropellerError::Refused(why)) => why,
        other => panic!("not refused: {:?}", other.map(|r| r.stations.len())),
    }
}

/// Chord within 0.5 %, twist within 0.1° (which changes the thrust in
/// flight by about 1.3 %), thickness and camber within 0.2 % of the chord.
fn assert_read(found: &BladeReading, made: &Modelled) {
    assert_eq!(found.azimuths.len(), made.blades);
    assert!((found.radius - made.radius).abs() < 0.05);
    assert!(
        (found.blade_start - made.hub).abs() < 0.3,
        "{}",
        found.blade_start
    );
    assert!(found.stations.len() >= 30, "{}", found.stations.len());
    for station in &found.stations {
        let r = station.radius;
        let (chord, twist) = ((made.chord)(r), (made.twist)(r));
        let off = (station.twist - twist).to_degrees();
        assert!((station.chord / chord - 1.0).abs() < 5e-3, "chord at {r}");
        assert!(off.abs() < 0.1, "twist at {r}: off by {off}°");
        assert!((station.outline.thickness() - made.section.thickness()).abs() < 2e-3);
        assert!((station.outline.camber() - made.section.camber()).abs() < 2e-3);
    }
}

/// A section as it lies on its blade is where the blade was modelled, on the
/// blade that points along +x.
fn assert_on_blade(found: &BladeReading, made: &Modelled) {
    let blade = (0..made.blades)
        .max_by(|&a, &b| {
            let along = |blade| found.blade_direction(blade)[0];
            along(a).total_cmp(&along(b))
        })
        .expect("a blade");
    let [turns, pulls] = [made.ahead, made.up].map(|yes| if yes { 1.0 } else { -1.0 });
    for station in &found.stations {
        let r = station.radius;
        let (chord, (s, c)) = ((made.chord)(r), (made.twist)(r).sin_cos());
        let points = found.section_on_blade(blade, station);
        assert_eq!(points.len(), station.outline.points().len());
        for (point, p) in points.iter().zip(made.section.points()) {
            let (x, y) = (chord * (p[0] - 0.25), chord * p[1]);
            let angle = -turns * (x * c + y * s) / r;
            let expected = [r * angle.cos(), r * angle.sin(), pulls * (y * c - x * s)];
            let off = v3::distance(*point, expected);
            assert!(off < 0.3, "{off} mm off at {r} mm from the axis");
        }
    }
}

#[test]
fn every_hand_and_number_of_blades_is_read_back() {
    for (blades, ahead, up) in [
        (2, true, true),
        (3, false, true),
        (4, true, false),
        (5, false, false),
    ] {
        let made = Modelled {
            blades,
            ahead,
            up,
            ..modelled()
        };
        let found = read(&made.mesh(), &about(Z)).expect("a propeller");
        assert_read(&found, &made);
        let sign = |yes: bool| if yes { 1.0 } else { -1.0 };
        assert!((found.thrust_direction[2] - sign(up)).abs() < 1e-12);
        assert!((found.rotation_axis[2] - sign(ahead)).abs() < 1e-12);
        assert_eq!(found.clockwise(), ahead == up);
        assert!(found.notes.is_empty(), "{:?}", found.notes);
        assert_on_blade(&found, &made);
    }
}

/// Turned and moved in space, its axis found among candidates: the first is
/// across the propeller.
#[test]
fn a_propeller_anywhere_is_read_about_the_right_candidate() {
    let made = modelled();
    let (s, c) = 0.7f64.sin_cos();
    let turn = |p: Vec3| [p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s];
    let at = [300.0, -40.0, 25.0];
    let mesh = made.mesh().moved(|p| v3::add(turn(p), at));
    let options = ReadOptions {
        candidates: vec![
            Axis {
                origin: at,
                direction: [0.0, 1.0, 0.0],
            },
            Axis {
                origin: at,
                direction: turn([0.0, 0.0, 1.0]),
            },
        ],
        ..ReadOptions::default()
    };
    let found = read(&mesh, &options).expect("a propeller");
    assert_read(&found, &made);
    assert!(v3::distance(found.thrust_direction, turn([0.0, 0.0, 1.0])) < 1e-9);
}

#[test]
fn reversed_and_with_a_later_start() {
    let made = modelled();
    let options = ReadOptions {
        reverse: true,
        blade_start: Some(30.0),
        ..about(Z)
    };
    let found = read(&made.mesh(), &options).expect("a propeller");
    // Turning backward it pulls the other way, its thin edge ahead, whose
    // drag is not in the numbers (NACA TN 3361: twice a NACA 0012's).
    assert_eq!(found.notes.len(), 1, "{:?}", found.notes);
    assert!(found.notes[0].contains("rear edge ahead"));
    assert!(found.rotation_axis[2] < 0.0 && found.thrust_direction[2] < 0.0);
    assert_eq!(found.blade_start, 30.0);
    let outer = found.stations.last().expect("stations");
    assert!((outer.twist - (made.twist)(outer.radius)).abs() < 0.02);
}

#[test]
fn what_is_no_open_propeller_is_refused() {
    let made = modelled();
    // A ring around the tips.
    let mut ducted = made.mesh();
    let hub = Modelled {
        blades: 0,
        hub: 130.0,
        bore: 122.0,
        ..modelled()
    }
    .mesh();
    let first = ducted.points.len() as u32;
    ducted.points.extend(hub.points);
    ducted
        .triangles
        .extend(hub.triangles.iter().map(|t| t.map(|i| i + first)));
    let found = why(read(&ducted, &about(Z)));
    assert!(found.contains("ring closes"), "{found}");
    // Said too where other axes were tried after the likeliest.
    let several = ReadOptions {
        candidates: vec![
            Z,
            Axis {
                direction: [1.0, 0.0, 0.0],
                ..Z
            },
        ],
        ..ReadOptions::default()
    };
    let found = why(read(&ducted, &several));
    assert!(found.contains("ring closes"), "{found}");
    // An axis beside the propeller's.
    let beside = Axis {
        origin: [6.0, 9.0, 0.0],
        ..Z
    };
    let found = why(read(&made.mesh(), &about(beside)));
    assert!(found.contains("other pieces"), "{found}");
    // One blade a little out of its place.
    let turned = made.mesh().moved(|p| {
        if p[0] < 0.0 && p[0].hypot(p[1]) > 15.0 {
            let (s, c) = 0.08f64.sin_cos();
            [p[0] * c - p[1] * s, p[0] * s + p[1] * c, p[2]]
        } else {
            p
        }
    });
    let found = why(read(&turned, &about(Z)));
    assert!(found.contains("evenly spaced"), "{found}");
    // A tube alone.
    let tube = Modelled {
        blades: 0,
        ..modelled()
    };
    let found = why(read(&tube.mesh(), &about(Z)));
    assert!(found.contains("no separate blades"), "{found}");
    // A start inside the hub, no axis at all, an open body.
    let inside = ReadOptions {
        blade_start: Some(5.0),
        ..about(Z)
    };
    assert!(why(read(&made.mesh(), &inside)).contains("lies in the hub"));
    let none = ReadOptions::default();
    assert!(why(read(&made.mesh(), &none)).contains("axis was not found"));
    let mut open = made.mesh();
    open.triangles.drain(4000..4010);
    assert!(why(read(&open, &about(Z))).contains("not closed"));
}

/// The strips' forces add up to the thrust along the axis and their moments
/// about it to the torque against the rotation, wherever the propeller is.
#[test]
fn the_blades_loads_add_up_to_thrust_and_torque() {
    let made = Modelled {
        blades: 3,
        ahead: false,
        ..modelled()
    };
    let at = [50.0, 20.0, -10.0];
    let mesh = made.mesh().moved(|p| v3::add(p, at));
    let axis = Axis { origin: at, ..Z };
    let found = read(&mesh, &about(axis)).expect("a propeller");
    let operation = Operation {
        speed: 4.0,
        rotation: rpm(6000.0),
        air: air(),
    };
    let performance = found
        .rotor()
        .and_then(|rotor| rotor.performance(&operation, &Control::none()))
        .expect("a performance");
    assert!(performance.thrust > 2.0, "{}", performance.thrust);
    let power = performance.torque * operation.rotation;
    assert!((performance.power / power - 1.0).abs() < 1e-12);
    let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
    for blade in blade_loads(&found, &performance) {
        for strip in &blade.strips {
            force = v3::add(force, strip.force);
            let arm = v3::sub(strip.point, at);
            moment = v3::add(moment, v3::cross(arm, strip.force));
            // The strip lies on its own blade.
            assert!(v3::dot(arm, blade.direction) > 0.9 * strip.from);
        }
    }
    let thrust = v3::dot(force, found.thrust_direction);
    assert!((thrust / performance.thrust - 1.0).abs() < 1e-9);
    assert!(v3::norm(force) - thrust < 0.01 * thrust);
    let torque = -v3::dot(moment, found.rotation_axis);
    let expected = 1000.0 * performance.torque;
    assert!(
        (torque / expected - 1.0).abs() < 1e-9,
        "{torque} {expected}"
    );
}

/// Blades bent from a plate, their nose round and their rear edge cut off
/// square, which is the thicker one (mitcad#8138): they pull to the side they
/// are bent to, whichever hand they have and way they point. A flat one, and a
/// wind turbine's, which may be bent either way (W-559), are told by the round
/// nose; with two square edges nothing tells, and the note says so.
#[test]
fn a_bent_plates_square_edge_does_not_lead() {
    let section = |bend: f64, nose: bool| {
        let half = |x: f64| {
            let left = if nose { 1.0 - (x / 0.13).sqrt() } else { 0.0 };
            0.03 * (1.0 - left.max(0.0).powi(3))
        };
        let line = |x: f64| 4.0 * bend * x * (1.0 - x);
        let above = (0..PLACES).rev().map(place);
        let below = (1..PLACES).map(place);
        let points: Vec<[f64; 2]> = above
            .map(|x| [x, line(x) + half(x)])
            .chain(below.map(|x| [x, line(x) - half(x)]))
            .collect();
        Outline::on_chord(&points, [0.0, 0.0], [1.0, 0.0]).expect("a section")
    };
    let turned = |section: Outline, used_as: RotorUse, ahead: bool, up: bool| {
        let made = Modelled {
            blades: 3,
            ahead,
            up,
            chord: |_| 26.0,
            section,
            ..modelled()
        };
        let options = ReadOptions {
            used_as,
            ..about(Z)
        };
        read(&made.mesh(), &options).expect("a rotor")
    };
    let hands = [(true, true), (false, true), (true, false), (false, false)];
    for (used_as, bend, hands, told) in [
        (RotorUse::Fan, 0.07, &hands[..], "are alike"),
        (RotorUse::Propeller, 0.07, &hands[..], "are alike"),
        (RotorUse::Propeller, 0.0, &hands[..2], "The round one"),
        (RotorUse::WindTurbine, 0.07, &hands[..2], "The round one"),
        (RotorUse::WindTurbine, -0.07, &hands[..2], "The round one"),
    ] {
        for &(ahead, up) in hands {
            let found = turned(section(bend, true), used_as, ahead, up);
            let sign = |yes: bool| if yes { 1.0 } else { -1.0 };
            let what = format!("{used_as:?} {bend} {ahead} {up}");
            assert_eq!(found.rotation_axis[2], sign(ahead), "{what}");
            assert_eq!(found.thrust_direction[2], sign(up), "{what}");
            assert!(found.notes[0].contains(told), "{what}: {:?}", found.notes);
            let middle = &found.stations[found.stations.len() / 2];
            let twist = (modelled().twist)(middle.radius);
            assert!((middle.twist - twist).abs() < 0.03, "{what}: {middle:?}");
            // The chord begins at the nose's farthest point, a little beside
            // the middle line's end.
            assert!((middle.outline.camber() - bend).abs() < 0.015, "{what}");
        }
    }
    let found = turned(section(-0.07, false), RotorUse::WindTurbine, true, true);
    assert!(found.notes[0].contains("are alike"), "{:?}", found.notes);
}

/// The same propeller 8 % thick with a trailing edge of 5 % of the chord, as
/// prints and moulds have it (1 mm on 20 mm): its thinner nose still leads,
/// whichever hand it has, and its reader is asked to look. Worked out apart
/// (a second blade element program on the outline): 65 to 68 W standing at
/// 6000 rpm on an even chord of 20 mm, and 57 to 59 W at 10 m/s, where the
/// blade read back to front gave 34 to 38 W and 12 to 14 W and pulled back.
#[test]
fn a_blunt_rear_edge_does_not_turn_the_propeller_round() {
    let sharp = Outline::naca4(0.04, 0.4, 0.08);
    let loops: Vec<[f64; 2]> = sharp
        .points()
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let side = if 2 * i < sharp.points().len() {
                0.5
            } else {
                -0.5
            };
            [p[0], p[1] + side * 0.05 * p[0]]
        })
        .collect();
    let (section, _) = Outline::from_loop(&loops, false).expect("a section");
    for (ahead, up) in [(true, true), (false, true)] {
        let made = Modelled {
            ahead,
            up,
            chord: |_| 20.0,
            section: section.clone(),
            ..modelled()
        };
        let found = read(&made.mesh(), &about(Z)).expect("a propeller");
        assert_read(&found, &made);
        let turns = if ahead { 1.0 } else { -1.0 };
        assert!((found.rotation_axis[2] - turns).abs() < 1e-12);
        assert!((found.thrust_direction[2] - 1.0).abs() < 1e-12);
        assert_eq!(found.notes.len(), 1, "{:?}", found.notes);
        assert!(found.notes[0].contains("rear edge is thick"));
        let rotor = found.rotor().expect("a rotor");
        for (speed, least, most) in [(0.0, 60.0, 73.0), (10.0, 52.0, 64.0)] {
            let operation = Operation {
                speed,
                rotation: rpm(6000.0),
                air: air(),
            };
            let performance = rotor
                .performance(&operation, &Control::none())
                .expect("a performance");
            let (power, thrust) = (performance.power, performance.thrust);
            println!("{speed} m/s: {thrust:.2} N, {power:.1} W");
            assert!((least..most).contains(&power), "{speed}: {power} W");
            assert!(thrust > 3.0, "{speed}: {thrust} N");
        }
    }
}
