// SPDX-License-Identifier: MIT
//! Surfaces read off triangulations of wings with known chord, twist,
//! sweep, dihedral and section.

use mitcad_aero::reader::{
    Frame, ReadSurface, Solid, SurfaceInput, find_directions, read_fuselage, read_surface,
    symmetry_plane,
};
use mitcad_aero::{Control, Role};
use mitcad_airfoil::Outline;
use mitcad_vec3::Vec3;

use crate::loft::{Rib, loft, mirrored, rib};

fn frame() -> Frame {
    Frame::new([0.0; 3], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]).expect("a frame")
}

fn read(role: Role, solids: Vec<&Solid>, controls: Vec<&Solid>, half: bool) -> ReadSurface {
    let input = SurfaceInput {
        name: "Wing",
        role,
        solids,
        half,
        controls,
    };
    read_surface(&input, &frame(), &Control::none()).expect("a surface")
}

/// Holds the stations nearest to given places: y (m), leading edge (m),
/// chord (m), twist (degrees).
fn holds(read: &ReadSurface, wanted: &[(f64, Vec3, f64, f64)]) {
    for &(place, leading, chord, twist) in wanted {
        let axis = if read.surface.role == Role::Fin { 2 } else { 1 };
        let list = &read.surface.stations;
        let i = list
            .iter()
            .position(|s| s.leading[axis] >= place - 1e-9)
            .unwrap_or(list.len() - 1);
        let (a, b) = (&list[i.max(1) - 1], &list[i.max(1)]);
        let t = (place - a.leading[axis]) / (b.leading[axis] - a.leading[axis]);
        // As the strips read between the stations.
        let between = a.toward(b, t);
        for (k, wanted) in leading.iter().enumerate() {
            let found = between.leading[k];
            assert!(
                (found - wanted).abs() < 0.005 * chord,
                "{place}: {k} {found}"
            );
        }
        let found = between.chord;
        assert!(
            (found / chord - 1.0).abs() < 0.005,
            "{place}: chord {found}"
        );
        let found = between.twist.to_degrees();
        assert!((found - twist).abs() < 0.1, "{place}: twist {found}");
    }
}

/// A wing whose halves are bodies of their own: straight to 400 mm, then
/// tapered and swept, 5° of dihedral, from 3° at the root to 1° at the tip.
fn halves() -> (Solid, Solid) {
    let lean = 5.0_f64.to_radians();
    let ribs = [
        rib([0.0, 0.0, 0.0], 200.0, 3.0),
        rib([0.0, 400.0, 400.0 * lean.tan()], 200.0, 3.0),
        rib([40.0, 800.0, 800.0 * lean.tan()], 140.0, 1.0),
    ];
    let right = loft(&Outline::naca4(0.04, 0.4, 0.12), &ribs, lean, false);
    let left = mirrored(&right);
    (left, right)
}

#[test]
fn a_wing_is_read_back() {
    let (left, right) = halves();
    let found = read(Role::Wing, vec![&left, &right], vec![], false);
    println!("{:?}", found.surface.stations);
    let rise = 5.0_f64.to_radians().tan();
    // The ribs lean, so a cut along the middle plane meets the loft a
    // little beside its ribs; between them it is straight.
    holds(
        &found,
        &[
            (0.2, [0.0, 0.2, 0.2 * rise], 0.200, 3.0),
            (0.6, [0.020, 0.6, 0.6 * rise], 0.170, 2.18),
        ],
    );
    assert!(
        found.surface.mirrored && found.notes.is_empty(),
        "{:?}",
        found.notes
    );
    // The strips read it so too: halfway along the tapered part, whose edges are
    // straight, asin((200 sin 3° + 140 sin 1°) / 2 / 170) = 2.18° and not 2°.
    let strips = found.surface.strips(0, 80, &[]).expect("strips");
    let middle = strips
        .iter()
        .min_by(|a, b| {
            let off = |s: &mitcad_aero::Strip| (s.middle()[1] - 0.6).abs();
            off(a).total_cmp(&off(b))
        })
        .expect("a strip");
    let degrees = middle.twist.to_degrees();
    assert!((degrees - 2.18).abs() < 0.15, "{degrees}");
    // The break of the planform is one station, where it is.
    assert_eq!(found.surface.stations.len(), 3);
    let place = found.surface.stations[1].leading[1];
    assert!((place - 0.4).abs() < 0.002, "{place}");
    assert!(
        (found.surface.area() - 0.296).abs() < 0.003,
        "{}",
        found.surface.area()
    );
    for outline in &found.outlines {
        assert!(
            (outline.thickness() - 0.12).abs() < 0.002,
            "{}",
            outline.thickness()
        );
        assert!(
            (outline.camber() - 0.04).abs() < 0.001,
            "{}",
            outline.camber()
        );
    }
}

/// Half a wing on the left side, its other half its mirror image.
#[test]
fn half_a_wing_is_mirrored() {
    let (left, _) = halves();
    let input = [SurfaceInput {
        name: "Wing",
        role: Role::Wing,
        solids: vec![&left],
        half: true,
        controls: vec![],
    }];
    let plane = symmetry_plane(&input, [0.0, 1.0, 0.0]);
    assert!(plane.abs() < 20.0, "{plane}");
    let found = read(Role::Wing, vec![&left], vec![], true);
    assert!(found.surface.mirrored);
    let rise = 5.0_f64.to_radians().tan();
    holds(&found, &[(0.6, [0.020, 0.6, 0.6 * rise], 0.170, 2.18)]);
}

/// A hollow wing with a spar inside: only its outer side counts.
#[test]
fn a_hollow_wing_with_a_spar_is_its_outside() {
    let section = Outline::naca4(0.0, 0.4, 0.12);
    let ribs = |x: f64, chord: f64, y: [f64; 2]| {
        [
            rib([x, y[0], 0.0], chord, 0.0),
            rib([x, y[1], 0.0], chord, 0.0),
        ]
    };
    let mut skin = loft(&section, &ribs(0.0, 200.0, [-500.0, 500.0]), 0.0, false);
    // The hollow, its triangles turned inward.
    let hollow = loft(&section, &ribs(10.0, 170.0, [-495.0, 495.0]), 0.0, false);
    let count = skin.points.len() as u32;
    skin.points.extend(&hollow.points);
    skin.triangles.extend(
        hollow
            .triangles
            .iter()
            .map(|t| [t[0], t[2], t[1]].map(|i| i + count)),
    );
    let spar = loft(&section, &ribs(60.0, 30.0, [-490.0, 490.0]), 0.0, false);
    let found = read(Role::Wing, vec![&skin, &spar], vec![], false);
    holds(
        &found,
        &[(0.0, [0.0; 3], 0.2, 0.0), (0.4, [0.0, 0.4, 0.0], 0.2, 0.0)],
    );
    assert_eq!(found.surface.stations.len(), 2);
}

/// An aileron as a body of its own behind a gap, and one that is the whole
/// tail.
#[test]
fn control_bodies_give_their_ends_and_hinges() {
    let section = Outline::naca4(0.02, 0.4, 0.12);
    let piece = |from: f64, to: f64, y: [f64; 2]| {
        let ribs = y.map(|y| Rib {
            from,
            to,
            ..rib([0.0, y, 0.0], 200.0, 0.0)
        });
        loft(&section, &ribs, 0.0, false)
    };
    let inner = piece(0.0, 1.0, [-300.0, 300.0]);
    let outer = piece(0.0, 0.74, [300.0, 600.0]);
    let aileron = piece(0.76, 1.0, [300.0, 600.0]);
    let (outer_left, aileron_left) = (mirrored(&outer), mirrored(&aileron));
    let found = read(
        Role::Wing,
        vec![&inner, &outer, &outer_left],
        vec![&aileron, &aileron_left],
        false,
    );
    println!("{:?}", found.controls);
    for [from, to, hinge] in &found.controls {
        assert!((from - 0.5).abs() < 0.01 && (to - 1.0).abs() < 0.01);
        assert!((hinge - 0.75).abs() < 0.01, "{hinge}");
    }
    holds(
        &found,
        &[
            (0.1, [0.0, 0.1, 0.0], 0.2, 0.0),
            (0.45, [0.0, 0.45, 0.0], 0.2, 0.0),
        ],
    );

    let tail = piece(0.0, 1.0, [-200.0, 200.0]);
    let whole = read(Role::Tailplane, vec![], vec![&tail], false);
    assert_eq!(whole.controls.len(), 1);
    assert_eq!(whole.controls[0][2], 0.0);
}

/// A fin stands up; two of them are one and its mirror image.
#[test]
fn fins_are_read_upward() {
    let section = Outline::naca4(0.0, 0.4, 0.09);
    let fin = |y: f64| {
        let ribs = [
            rib([600.0, y, 0.0], 130.0, 0.0),
            rib([640.0, y, 180.0], 80.0, 0.0),
        ];
        loft(&section, &ribs, 0.0, true)
    };
    let one = fin(0.0);
    let found = read(Role::Fin, vec![&one], vec![], false);
    assert!(!found.surface.mirrored);
    holds(&found, &[(0.09, [0.620, 0.0, 0.09], 0.105, 0.0)]);
    let (left, right) = (fin(-200.0), fin(200.0));
    let found = read(Role::Fin, vec![&left, &right], vec![], false);
    assert!(found.surface.mirrored);
    holds(&found, &[(0.09, [0.620, 0.2, 0.09], 0.105, 0.0)]);
}

/// The aircraft drawn in other axes of the design: its directions come from
/// the tail and the fin, or from the wing's section alone.
#[test]
fn the_directions_are_found() {
    // Flying along +y, its right wing along +x, up along +z: x aft becomes
    // −y, y right becomes +x.
    let turned = |solid: &Solid| Solid {
        points: solid.points.iter().map(|p| [p[1], -p[0], p[2]]).collect(),
        triangles: solid.triangles.clone(),
    };
    let (left, right) = halves();
    let section = Outline::naca4(0.0, 0.4, 0.09);
    let tail = loft(
        &section,
        &[
            rib([650.0, -250.0, 20.0], 100.0, 0.0),
            rib([650.0, 250.0, 20.0], 100.0, 0.0),
        ],
        0.0,
        false,
    );
    let fin = loft(
        &section,
        &[
            rib([630.0, 0.0, 20.0], 130.0, 0.0),
            rib([690.0, 0.0, 200.0], 80.0, 0.0),
        ],
        0.0,
        true,
    );
    let [left, right, tail, fin] = [left, right, tail, fin].map(|s| turned(&s));
    let input = |role, solids| SurfaceInput {
        name: "Part",
        role,
        solids,
        half: false,
        controls: vec![],
    };
    let wing = || input(Role::Wing, vec![&left, &right]);
    let all = [
        wing(),
        input(Role::Tailplane, vec![&tail]),
        input(Role::Fin, vec![&fin]),
    ];
    let wanted = ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert_eq!(find_directions(&all), Ok(wanted));
    assert_eq!(find_directions(&[wing()]), Ok(wanted));
    let frame = Frame::new([0.0; 3], wanted.0, wanted.1).expect("a frame");
    assert_eq!(frame.right, [1.0, 0.0, 0.0]);
    let p = frame.point([10.0, -20.0, 30.0]);
    assert!((p[0] - 0.020).abs() < 1e-12 && (p[1] - 0.010).abs() < 1e-12);
    let back = frame.design_point(p);
    assert!((back[1] + 20.0).abs() < 1e-9);
    // Across the plane of symmetry, here at x = 5.
    let beside = Frame::new([5.0, 0.0, 0.0], wanted.0, wanted.1).expect("a frame");
    assert_eq!(beside.mirrored([12.0, -20.0, 30.0]), [-2.0, -20.0, 30.0]);
}

/// A spindle's cuts: volume and surface of a body of revolution.
#[test]
fn a_fuselage_is_read() {
    let around = 48;
    let radius = |t: f64| 40.0 * (std::f64::consts::PI * t).sin().max(0.0).sqrt();
    let mut points: Vec<Vec3> = Vec::new();
    let steps = 60;
    for i in 0..=steps {
        let t = 0.002 + 0.996 * f64::from(i) / f64::from(steps);
        for k in 0..around {
            let a = std::f64::consts::TAU * f64::from(k) / f64::from(around);
            points.push([900.0 * t, radius(t) * a.cos(), radius(t) * a.sin()]);
        }
    }
    let mut triangles = Vec::new();
    for i in 0..steps {
        for k in 0..around {
            let n = (k + 1) % around;
            let [a, b, c, d] = [
                i * around + k,
                i * around + n,
                (i + 1) * around + k,
                (i + 1) * around + n,
            ]
            .map(|v| v as u32);
            triangles.extend([[a, d, b], [a, c, d]]);
        }
    }
    let last = (steps * around) as u32;
    for k in 1..around as u32 - 1 {
        triangles.push([0, k, k + 1]);
        triangles.push([last, last + k + 1, last + k]);
    }
    let body = Solid { points, triangles };
    let read = read_fuselage(&[&body], &frame(), false, &Control::none()).expect("a fuselage");
    // ∫ π r² dx = 1600 π · 900 · 2/π mm³.
    let volume = 1600.0 * 900.0 * 2.0 * 1e-9;
    println!("{} {}", read.volume(), read.fineness());
    assert!(
        (read.volume() / volume - 1.0).abs() < 0.02,
        "{}",
        read.volume()
    );
    assert!((read.length() - 0.896).abs() < 0.002);
    assert!((read.fineness() - 11.2).abs() < 0.2, "{}", read.fineness());
}

#[test]
fn bodies_that_are_no_wing_are_refused() {
    let why = |solids: Vec<&Solid>| {
        let input = SurfaceInput {
            name: "Wing",
            role: Role::Wing,
            solids,
            half: false,
            controls: vec![],
        };
        read_surface(&input, &frame(), &Control::none())
            .expect_err("a refusal")
            .to_string()
    };
    let section = Outline::naca4(0.02, 0.4, 0.12);
    let ribs = |x: f64, z: f64| {
        [
            rib([x, -400.0, z], 200.0, 0.0),
            rib([x, 400.0, z], 200.0, 0.0),
        ]
    };
    let wing = loft(&section, &ribs(0.0, 0.0), 0.0, false);
    // An end missing.
    let mut open = wing.clone();
    open.triangles.truncate(open.triangles.len() / 2);
    assert!(why(vec![&open]).contains("are not closed"));
    let above = loft(&section, &ribs(0.0, 150.0), 0.0, false);
    assert!(why(vec![&wing, &above]).contains("pieces above each other"));
    let bar = Solid {
        points: vec![
            [0.0, -400.0, 0.0],
            [200.0, -400.0, 0.0],
            [200.0, -400.0, 40.0],
            [0.0, -400.0, 40.0],
            [0.0, 400.0, 0.0],
            [200.0, 400.0, 0.0],
            [200.0, 400.0, 40.0],
            [0.0, 400.0, 40.0],
        ],
        triangles: vec![
            [0, 1, 2],
            [0, 2, 3],
            [4, 6, 5],
            [4, 7, 6],
            [0, 4, 5],
            [0, 5, 1],
            [1, 5, 6],
            [1, 6, 2],
            [2, 6, 7],
            [2, 7, 3],
            [3, 7, 4],
            [3, 4, 0],
        ],
    };
    let bar_why = why(vec![&bar]);
    assert!(
        bar_why.contains("no thin trailing edge") || bar_why.contains("too few points"),
        "{bar_why}"
    );
}
