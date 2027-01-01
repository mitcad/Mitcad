// SPDX-License-Identifier: MIT
//! A blade's sections, end and volume against values computed by
//! tools/propeller-reference.py, which shares no code with them; the net
//! against the sections; the tips, the two hands and the clearance; and the
//! values that make no propeller.

use super::super::definition::{BladeStation, HubTransition, PropellerUse, Rotation};
use super::super::{Laid, Operation, PropellerOutput};
use super::*;
use crate::sketch::airfoil::{AirfoilProfile, TrailingEdge};

fn naca(code: &str) -> Box<AirfoilProfile<f64>> {
    Box::new(AirfoilProfile::from_designation(code).unwrap())
}

fn station(id: &str, radius: f64, section: BladeSection<f64>) -> BladeStation<f64> {
    BladeStation {
        id: id.to_owned(),
        name: None,
        radius: Some(radius),
        radius_ratio: None,
        section,
        blade_angle: None,
        sweep: None,
        lean: None,
    }
}

fn airfoil(chord: f64) -> BladeSection<f64> {
    BladeSection::Airfoil {
        chord,
        profile: None,
    }
}

/// The reference's example: 300 mm, a round shank of 14 mm, an ellipse,
/// the widest chord at half the radius and a narrower one outside, a pitch
/// of 150 mm and an elliptical tip of 12 mm.
fn example() -> PropellerDef<f64> {
    PropellerDef {
        plane: None,
        center: Default::default(),
        start_angle: None,
        rotation: Rotation::Clockwise,
        used_as: PropellerUse::Propeller,
        diameter: 300.0,
        count: 3.0,
        hub_diameter: 40.0,
        hub_length: 32.0,
        bore_diameter: Some(8.0),
        profile: naca("4412"),
        stations: vec![
            station("s1", 22.0, BladeSection::Circle { diameter: 14.0 }),
            station("s2", 30.0, BladeSection::Circle { diameter: 14.0 }),
            station(
                "s3",
                42.0,
                BladeSection::Ellipse {
                    chord: 20.0,
                    thickness: 11.0,
                },
            ),
            station("s4", 75.0, airfoil(34.0)),
            station("s5", 135.0, airfoil(18.0)),
        ],
        pitch: Some(150.0),
        twist_axis_ratio: None,
        trailing_edge: TrailingEdge::Standard,
        tip: BladeTip::Elliptical {
            length: 12.0,
            chord_reference_ratio: None,
        },
        least_thickness: None,
        transition: None,
        blend_radius: None,
        output: PropellerOutput::Joined,
        operation: Operation::NewBody,
        participants: Vec::new(),
        at: None,
        links: std::collections::BTreeMap::new(),
    }
}

/// The example with blade angles, degrees, from the ellipse outward.
fn angled(angles: [f64; 3]) -> PropellerDef<f64> {
    let mut def = example();
    def.pitch = None;
    for (station, angle) in def.stations[2..].iter_mut().zip(angles) {
        station.blade_angle = Some(angle.to_radians());
    }
    def
}

#[track_caller]
fn near(found: f64, expected: f64, tolerance: f64) {
    assert!(
        (found - expected).abs() <= tolerance,
        "{found}, not {expected}"
    );
}

fn area_at(blade: &Blade, r: f64) -> f64 {
    let spot = blade.spot(r);
    blade.outlines[spot.from]
        .between(&blade.outlines[spot.to], spot.share[0])
        .area()
        * spot.size[0]
        * spot.size[0]
}

#[test]
fn the_sections_are_those_of_the_reference() {
    let blade = Blade::new(&example()).unwrap();
    // Radius, chord, blade angle and area.
    for (r, chord, angle, area) in [
        (22.0, 14.0, 33.130_745, 153.936_52),
        (30.0, 14.0, 33.130_745, 153.936_52),
        (36.0, 16.302_583, 32.251_648, 161.770_80),
        (42.0, 20.0, 29.614_355, 172.785_89),
        (60.0, 29.681_049, 21.696_984, 192.962_92),
        (75.0, 34.0, 17.656_787, 95.366_34),
        (100.0, 27.981_481, 13.427_042, 64.591_99),
        (120.0, 20.5, 11.251_726, 34.669_29),
        (135.0, 18.0, 10.028_440, 26.728_97),
    ] {
        let at = blade.at(r);
        near(at.chord, chord, 1e-5);
        near(at.blade_angle.to_degrees(), angle, 1e-3);
        near(area_at(&blade, r), area, 1e-3 * area);
    }
    // Widest at its widest station, and 12 % thick there.
    let widest = blade.widest();
    near(widest.chord, 34.0, 1e-9);
    near(widest.radius, 75.0, 1e-9);
    near(widest.thickness, 0.12 * 34.0, 0.02);
    near(blade.at(26.0).thickness, 14.0, 1e-3);
}

/// A wind turbine's blade (mitcad#8139) has every chord, angle and thickness
/// of the propeller's; its sections are the same ones in a mirror at the
/// chord, a plate's too, the upper surface still on the normal's side.
#[test]
fn a_wind_turbines_camber_is_turned_over() {
    let mut plated = example();
    plated.stations[4].section = BladeSection::Plate {
        chord: 18.0,
        thickness: 1.5,
        camber_ratio: Some(0.06),
        camber_position_ratio: None,
    };
    for def in [example(), plated] {
        let turbine = PropellerDef {
            used_as: PropellerUse::WindTurbine,
            ..def.clone()
        };
        let [propeller, turbine] = [def, turbine].map(|def| Blade::new(&def).unwrap());
        for r in [30.0, 75.0, 110.0, 135.0] {
            let [a, b] = [propeller.at(r), turbine.at(r)];
            near(b.chord, a.chord, 1e-9);
            near(b.blade_angle, a.blade_angle, 1e-9);
            near(b.thickness, a.thickness, 1e-3);
        }
        for station in [3, 4] {
            let [a, b] = [&propeller, &turbine].map(|blade| &blade.round[station]);
            let last = 2 * propeller.leading;
            let middle = |points: &[P2]| {
                let at = propeller.leading / 2;
                points[at][1] + points[last - at][1]
            };
            assert!(middle(a) * middle(b) < -1e-4, "bent the same way");
            for i in (0..=last).filter(|i| i % a.len() != last % a.len()) {
                let [p, q] = [a[i % a.len()], b[(last - i) % b.len()]];
                near(q[0], p[0], 1e-4);
                near(q[1], -p[1], 1e-4);
            }
        }
    }
}

#[test]
fn the_tip_ends_on_the_diameter() {
    let blade = Blade::new(&example()).unwrap();
    near(blade.tip_start(), 137.931_128, 1e-3);
    near(blade.reach(), 150.0, 1e-5);
    // Every tip, each reference: the same diameter, whatever its length.
    let tips = |length: f64, reference: Option<f64>| {
        [
            BladeTip::Flat,
            BladeTip::Rounded {
                length: 0.3 * length,
                chord_reference_ratio: reference,
            },
            BladeTip::Elliptical {
                length,
                chord_reference_ratio: reference,
            },
            BladeTip::Raked {
                length,
                rake_angle: 0.5,
                end_chord_ratio: 0.4,
                chord_reference_ratio: reference,
            },
            BladeTip::Pointed {
                length,
                chord_reference_ratio: reference,
            },
        ]
    };
    for (length, reference) in [(12.0, None), (6.0, Some(0.25)), (14.0, Some(0.0))] {
        for tip in tips(length, reference) {
            let def = PropellerDef { tip, ..example() };
            let blade = Blade::new(&def).unwrap();
            let farthest = (0..=2000)
                .map(|i| blade.hub_radius + (blade.end() - blade.hub_radius) * f64::from(i) / 2e3)
                .flat_map(|v| blade.round_at(v))
                .map(|p| p[0].hypot(p[1]))
                .fold(0.0, f64::max);
            assert!(farthest <= 150.0 + 1e-5, "{:?}: {farthest}", def.tip);
            assert!(farthest > 150.0 - 1e-3, "{:?}: {farthest}", def.tip);
            // A pointed one ends in a point, the others in a section.
            let end = blade.round_at(blade.end());
            let wide = end
                .iter()
                .map(|p| (p[1] - end[0][1]).hypot(p[2] - end[0][2]))
                .fold(0.0, f64::max);
            assert_eq!(wide == 0.0, blade.is_pointed(), "{:?}: {wide}", def.tip);
        }
    }
}

/// The net's cubics are the sections, in value and slope, and the volume
/// beyond the hub's surface is the reference's.
#[test]
fn the_net_is_the_blade() {
    let blade = Blade::new(&example()).unwrap();
    let nodes = blade.nodes().unwrap();
    assert!(nodes.len() < 80, "{} nodes", nodes.len());
    assert_eq!(nodes[1], 20.0);
    near(blade.volume(&nodes[1..]), 13_023.78, 5.0);
    let net = blade.net(&nodes);
    assert_eq!(net.len(), 2 * nodes.len());
    let control: Vec<Vec<P2>> = blade.outlines.iter().map(Outline::control).collect();
    let mut far = 0.0f64;
    for i in 0..nodes.len() - 1 {
        // The B-spline's own points are the piece's Bezier points but for
        // those at the nodes, midway in the steps' proportion.
        let node = |k: usize| -> Vec<Place> {
            if k == 0 {
                return net[0].clone();
            }
            if k + 1 == nodes.len() {
                return net[2 * k + 1].clone();
            }
            let (a, b) = (nodes[k] - nodes[k - 1], nodes[k + 1] - nodes[k]);
            net[2 * k]
                .iter()
                .zip(&net[2 * k + 1])
                .map(|(p, q)| [0, 1, 2].map(|m| (b * p[m] + a * q[m]) / (a + b)))
                .collect()
        };
        let rows = [
            node(i),
            net[2 * i + 1].clone(),
            net[2 * i + 2].clone(),
            node(i + 1),
        ];
        for t in [0.1, 0.37, 0.8] {
            let weights = [
                (1.0f64 - t).powi(3),
                3.0 * t * (1.0f64 - t).powi(2),
                3.0 * t * t * (1.0 - t),
                t * t * t,
            ];
            let exact = blade.row(nodes[i] + t * (nodes[i + 1] - nodes[i]), &control);
            for (j, point) in exact.iter().enumerate() {
                let off = [0, 1, 2]
                    .map(|m| (0..4).map(|k| weights[k] * rows[k][j][m]).sum::<f64>() - point[0][m]);
                far = far.max(off[0].hypot(off[1]).hypot(off[2]));
            }
        }
    }
    assert!(far <= 1.2 * NET_TOLERANCE * 34.0, "{far} mm");
}

/// The shank's net and the rest's are the whole one's surface, meet in the
/// same points and end where the last round station is.
#[test]
fn the_shank_has_a_net_of_its_own() {
    // The point `t` of the way through the span `i` of clamped cubics with
    // two rows at every node.
    fn at(net: &[Vec<Place>], nodes: &[f64], i: usize, t: f64, j: usize) -> Place {
        let node = |k: usize| -> Place {
            if k == 0 {
                return net[0][j];
            }
            if k + 1 == nodes.len() {
                return net[2 * k + 1][j];
            }
            let (a, b) = (nodes[k] - nodes[k - 1], nodes[k + 1] - nodes[k]);
            [0, 1, 2].map(|m| (b * net[2 * k][j][m] + a * net[2 * k + 1][j][m]) / (a + b))
        };
        let rows = [node(i), net[2 * i + 1][j], net[2 * i + 2][j], node(i + 1)];
        let s = 1.0 - t;
        let weights = [s * s * s, 3.0 * t * s * s, 3.0 * t * t * s, t * t * t];
        [0, 1, 2].map(|m| (0..4).map(|k| weights[k] * rows[k][m]).sum())
    }
    let blade = Blade::new(&example()).unwrap();
    let nodes = blade.nodes().unwrap();
    let shank = blade.shank(&nodes).unwrap();
    near(nodes[shank], 42.0, 1e-9);
    let net = blade.net(&nodes);
    let [inner, outer] = split_net(&net, &nodes, shank);
    assert_eq!(inner.last(), outer.first());
    assert_eq!(inner.len(), 2 * (shank + 1));
    assert_eq!(outer.len(), 2 * (nodes.len() - shank));
    for i in 0..nodes.len() - 1 {
        for t in [0.0, 0.3, 1.0] {
            for j in 0..net[0].len() {
                let whole = at(&net, &nodes, i, t, j);
                let piece = if i < shank {
                    at(&inner, &nodes[..=shank], i, t, j)
                } else {
                    at(&outer, &nodes[shank..], i - shank, t, j)
                };
                for (found, expected) in piece.into_iter().zip(whole) {
                    near(found, expected, 1e-9);
                }
            }
        }
    }
    // Along the shank the closing curve runs on from both surfaces without a
    // corner, at the airfoils it does not.
    let turn = |r: f64| -> f64 {
        let spot = blade.spot(r);
        let outline = blade.outlines[spot.from].between(&blade.outlines[spot.to], spot.share[0]);
        let into = |i: usize| {
            let control = &outline.curves[i].control;
            let (a, b) = (control[control.len() - 2], control[control.len() - 1]);
            [b[0] - a[0], b[1] - a[1]]
        };
        let closing = &outline.curves[2].control;
        let out = [closing[1][0] - closing[0][0], closing[1][1] - closing[0][1]];
        let from = into(0);
        (from[0] * out[1] - from[1] * out[0])
            .atan2(from[0] * out[0] + from[1] * out[1])
            .abs()
    };
    for r in [20.0, 26.0, 33.0, 38.0, 42.0] {
        assert!(turn(r) < 1e-3, "{r}: {}", turn(r));
    }
    assert!(turn(75.0) > 1.0, "{}", turn(75.0));

    // No round station outside the hub: no shank.
    let mut plain = example();
    plain.stations.drain(..3);
    plain.stations[0].radius = Some(30.0);
    plain.stations[0].section = airfoil(14.0);
    let blade = Blade::new(&plain).unwrap();
    assert_eq!(blade.shank(&blade.nodes().unwrap()), None);
}

#[test]
fn the_round_shank_stays_round_and_still() {
    let blade = Blade::new(&example()).unwrap();
    for r in [18.5, 22.0, 26.0, 30.0] {
        for p in blade.round_at(r) {
            near(p[1].hypot(p[2]), 7.0, 1e-4);
        }
    }
    let [first, last] = [22.0, 30.0].map(|r| blade.round_at(r));
    for (a, b) in first.iter().zip(&last) {
        near(a[1], b[1], 1e-9);
        near(a[2], b[2], 1e-9);
    }
    // Grown at the hub, and still round.
    let grown = Blade::new(&PropellerDef {
        transition: Some(HubTransition {
            length: 6.0,
            growth_ratio: 1.5,
        }),
        ..example()
    })
    .unwrap();
    near(grown.at(20.0).chord, 21.0, 1e-9);
    near(grown.at(23.0).chord, 17.5, 1e-9);
    near(grown.at(26.0).chord, 14.0, 1e-9);
    for p in grown.round_at(20.0) {
        near(p[1].hypot(p[2]), 10.5, 2e-4);
    }
}

#[test]
fn the_twist_follows_the_pitch_or_the_angles() {
    let blade = Blade::new(&example()).unwrap();
    for r in [42.0f64, 58.0, 90.0, 130.0] {
        let angle = (150.0 / (TAU * r)).atan();
        near(blade.at(r).blade_angle, angle, 1e-12);
    }
    let blade = Blade::new(&angled([38.0, 22.0, 11.0])).unwrap();
    for (r, angle) in [(42.0, 38.0), (75.0, 22.0), (135.0, 11.0)] {
        near(blade.at(r).blade_angle.to_degrees(), angle, 1e-9);
    }
    // Between two stations never beyond them.
    let mut before = 38.0;
    for i in 1..=93 {
        let angle = blade.at(42.0 + f64::from(i)).blade_angle.to_degrees();
        assert!(
            angle < before && angle > 11.0 - 1e-9,
            "{angle} after {before}"
        );
        before = angle;
    }
}

/// Swept and leaned stations lie where they say, and the blade's volume does
/// not change with them; without either nothing is different.
#[test]
fn sweep_and_lean_move_the_sections() {
    let plain = Blade::new(&example()).unwrap();
    let mut def = example();
    def.tip = BladeTip::Cylindrical;
    let straight = Blade::new(&def).unwrap();
    def.stations[3].sweep = Some(-4.0);
    def.stations[4].sweep = Some(12.0);
    def.stations[4].lean = Some(5.0);
    let moved = Blade::new(&def).unwrap();
    for (r, sweep, lean) in [(42.0, 0.0, 0.0), (75.0, -4.0, 0.0), (135.0, 12.0, 5.0)] {
        let (here, there) = (straight.round_at(r), moved.round_at(r));
        for (p, q) in here.iter().zip(&there) {
            near(q[0], p[0], 1e-12);
            near(q[1], p[1] + sweep, 1e-9);
            near(q[2], p[2] + lean, 1e-9);
        }
        near(moved.at(r).sweep, sweep, 1e-9);
        near(moved.at(r).lean, lean, 1e-9);
        assert_eq!(plain.at(r).sweep, 0.0);
    }
    let volume = |blade: &Blade| blade.volume(&blade.nodes().unwrap());
    near(volume(&moved), volume(&straight), 1e-3 * volume(&straight));
    // The net follows the bent axis too.
    let nodes = moved.nodes().unwrap();
    let net = moved.net(&nodes);
    let last = &net[net.len() - 1];
    let control: Vec<Vec<P2>> = moved.outlines.iter().map(Outline::control).collect();
    for (p, q) in last.iter().zip(moved.row(moved.end(), &control)) {
        near(p[1], q[0][1], 1e-9);
    }
}

/// A blade for a round duct is laid out past the cylinder all along its tip,
/// and what it says of itself ends on it.
#[test]
fn a_cylindrical_tip_is_laid_out_past_its_cylinder() {
    let def = PropellerDef {
        tip: BladeTip::Cylindrical,
        ..example()
    };
    let blade = Blade::new(&def).unwrap();
    assert!(blade.is_trimmed() && !blade.is_pointed());
    assert_eq!(blade.tip_start(), 150.0);
    for p in blade.round_at(blade.end()) {
        assert!(p[0].hypot(p[1]) > 151.0, "{p:?}");
    }
    // A wide chord is no reason to draw the blade in.
    let mut wide = def;
    wide.stations[4].section = airfoil(60.0);
    let blade = Blade::new(&wide).unwrap();
    near(blade.at(150.0).chord, 60.0, 1e-9);
}

fn plate(chord: f64, thickness: f64) -> BladeSection<f64> {
    BladeSection::Plate {
        chord,
        thickness,
        camber_ratio: Some(0.08),
        camber_position_ratio: Some(0.45),
    }
}

/// How thick the blade is square to its chord, near its leading edge's far
/// side to the trailing edge, at `r`: the least.
fn thinnest(blade: &Blade, r: f64) -> f64 {
    let points = blade.round_at(r);
    let spot = blade.spot(r);
    let (sin, cos) = spot.angle[0].sin_cos();
    // The section in its own plane, in millimeters from the leading edge.
    let flat: Vec<P2> = points
        .iter()
        .map(|p| [p[1] * cos - p[2] * sin, p[1] * sin + p[2] * cos])
        .collect();
    let nose = flat[blade.leading][0];
    // Behind the upper side's end come the points of the cut trailing edge.
    let (lower, upper) = (
        &flat[..=blade.leading],
        &flat[blade.leading..=2 * blade.leading],
    );
    let chord = blade.at(r).chord;
    lower
        .iter()
        .filter(|p| p[0] - nose > 0.4 * chord)
        .map(|p| {
            upper
                .windows(2)
                .map(|w| {
                    let d = [w[1][0] - w[0][0], w[1][1] - w[0][1]];
                    let along = ((p[0] - w[0][0]) * d[0] + (p[1] - w[0][1]) * d[1])
                        / (d[0] * d[0] + d[1] * d[1]).max(1e-30);
                    let t = along.clamp(0.0, 1.0);
                    (p[0] - w[0][0] - t * d[0]).hypot(p[1] - w[0][1] - t * d[1])
                })
                .fold(f64::INFINITY, f64::min)
        })
        .fold(f64::INFINITY, f64::min)
}

/// A plate is as thick between two stations of different chords as at them,
/// and its net is the blade.
#[test]
fn a_plate_keeps_its_thickness_between_the_stations() {
    let mut def = example();
    def.stations.drain(..3);
    def.stations[0].radius = Some(30.0);
    def.stations[0].section = plate(18.0, 1.2);
    def.stations[1].section = plate(36.0, 1.2);
    def.tip = BladeTip::Cylindrical;
    let blade = Blade::new(&def).unwrap();
    for r in [30.0, 47.0, 71.0, 100.0, 135.0, 149.0] {
        near(thinnest(&blade, r), 1.2, 0.003);
        // The area: the plate's length along its bend by its thickness, less
        // the round nose.
        let (chord, spot) = (blade.at(r).chord, blade.spot(r));
        let area = blade.outline_at(&spot).area() * chord * chord;
        near(area, 1.2 * chord * 1.017, 0.05 * area);
    }
    net_is_the_blade(&blade);
}

/// The least thickness holds from the hub to the end of a tip whose chord
/// gets shorter, at the trailing edge too, and a thick section stays.
#[test]
fn a_least_thickness_holds_to_the_tip() {
    let mut def = example();
    def.least_thickness = Some(0.8);
    def.tip = BladeTip::Rounded {
        length: 4.0,
        chord_reference_ratio: None,
    };
    let blade = Blade::new(&def).unwrap();
    // From the first airfoil on: the ellipse before it ends round.
    for r in [75.0, 100.0, 135.0, 145.0] {
        assert!(
            thinnest(&blade, r) >= 0.8 - 0.002,
            "{r}: {}",
            thinnest(&blade, r)
        );
    }
    let end = blade.end();
    assert!(blade.round_at(end)[0][0] > 149.0);
    let last = blade.round_at(end);
    let edge = [last[0], last[2 * blade.leading]];
    let thick = (edge[0][1] - edge[1][1]).hypot(edge[0][2] - edge[1][2]);
    near(thick, 0.8, 1e-4);
    let before = Blade::new(&example()).unwrap();
    near(blade.at(75.0).thickness, before.at(75.0).thickness, 0.01);
    net_is_the_blade(&blade);

    for (change, says) in [
        (
            BladeTip::Pointed {
                length: 9.0,
                chord_reference_ratio: None,
            },
            "ends in a point",
        ),
        (BladeTip::Flat, "too narrow"),
    ] {
        let least = if says == "too narrow" { 7.5 } else { 0.8 };
        let error = Blade::new(&PropellerDef {
            tip: change,
            least_thickness: Some(least),
            ..example()
        })
        .unwrap_err();
        assert!(error.contains(says), "{says}: {error}");
    }
}

/// The cubics between the nodes are the sections to within the tolerance.
#[track_caller]
fn net_is_the_blade(blade: &Blade) {
    let control: Vec<Vec<P2>> = blade.outlines.iter().map(Outline::control).collect();
    let nodes = blade.nodes().unwrap();
    assert!(nodes.len() < 120, "{} nodes", nodes.len());
    let widest = blade.stations.iter().map(|s| s.size).fold(0.0, f64::max);
    for w in nodes.windows(2) {
        let (a, b) = (
            blade.control_row(w[0], &control),
            blade.control_row(w[1], &control),
        );
        for t in [0.12, 0.6] {
            let exact = blade.control_row(w[0] + t * (w[1] - w[0]), &control);
            for (i, exact) in exact.iter().enumerate() {
                let found = cubic(&a[i], &b[i], w[1] - w[0], t);
                let off = [0, 1, 2].map(|k| found[k] - exact[0][k]);
                let far = off[0].hypot(off[1]).hypot(off[2]);
                assert!(far <= 2.0 * NET_TOLERANCE * widest, "{w:?} {t}: {far}");
            }
        }
    }
}

/// The leading edge is ahead of the plane of rotation and goes first.
#[test]
fn the_leading_edge_goes_first() {
    let blade = Blade::new(&example()).unwrap();
    let round = blade.round_at(75.0);
    let (nose, tail) = (round[blade.leading], round[0]);
    let angle = 17.656_787f64.to_radians();
    near(nose[1], -0.25 * 34.0 * angle.cos(), 1e-3);
    near(nose[2], 0.25 * 34.0 * angle.sin(), 1e-3);
    assert!(tail[1] > 20.0 && tail[2] < -5.0, "{tail:?}");
    assert_eq!(blade.hand, 1.0);
    let other = Blade::new(&PropellerDef {
        rotation: Rotation::Counterclockwise,
        ..example()
    })
    .unwrap();
    assert_eq!(other.hand, -1.0);
    assert_eq!(other.round_at(75.0), round);
}

#[test]
fn what_makes_no_propeller_is_refused_in_words() {
    let refused = |change: &dyn Fn(&mut PropellerDef<f64>), says: &str| {
        let mut def = example();
        change(&mut def);
        let error = Blade::new(&def)
            .and_then(|blade| Laid::of(blade).map(|_| ()))
            .expect_err(says);
        assert!(error.contains(says), "{says}: {error}");
    };
    refused(&|d| d.diameter = 0.0, "diameter must be greater");
    refused(&|d| d.count = 2.5, "whole number");
    refused(&|d| d.hub_diameter = 320.0, "smaller than the propeller");
    refused(&|d| d.hub_length = -1.0, "hub's length");
    refused(&|d| d.hub_length = 10.0, "too short for the blade's root");
    refused(&|d| d.hub_diameter = 13.0, "too wide for the hub");
    // A root 14 across on a hub 32 long leaves 9 at either end.
    for radius in [9.1, 30.0, 400.0] {
        refused(
            &|d| d.blend_radius = Some(radius),
            "too short for the blend",
        );
    }
    let blended = PropellerDef {
        blend_radius: Some(8.9),
        ..example()
    };
    assert!(Blade::new(&blended).is_ok());
    refused(&|d| d.bore_diameter = Some(40.0), "bore is too large");
    refused(&|d| d.pitch = Some(-20.0), "pitch must be greater");
    refused(&|d| d.stations[0].radius = Some(0.0), "greater than zero");
    refused(&|d| d.stations[3].radius = Some(35.0), "not in order");
    refused(&|d| d.stations[3].radius = Some(42.0), "same radius");
    refused(&|d| d.stations[4].radius = Some(145.0), "lies in the tip");
    refused(
        &|d| d.stations[4].radius = Some(160.0),
        "outside the propeller",
    );
    refused(
        &|d| d.stations[3].section = airfoil(-3.0),
        "chord must be greater",
    );
    refused(
        &|d| d.stations[3].section = airfoil(260.0),
        "too wide for the propeller",
    );
    refused(&|d| d.count = 14.0, "run into each other");
    refused(&|d| d.twist_axis_ratio = Some(1.2), "twist axis");
    refused(
        &|d| {
            d.tip = BladeTip::Elliptical {
                length: 135.0,
                chord_reference_ratio: None,
            };
            d.stations.truncate(1);
            d.stations.push(station("s2", 14.9, airfoil(12.0)));
            d.stations[0].radius = Some(8.0);
        },
        "no blade outside the hub",
    );
    refused(
        &|d| {
            d.tip = BladeTip::Rounded {
                length: 10.0,
                chord_reference_ratio: None,
            };
        },
        "too long for the chord",
    );
    refused(
        &|d| {
            d.transition = Some(HubTransition {
                length: 8.0,
                growth_ratio: 0.5,
            });
        },
        "growth of the transition",
    );
}

/// As many blades as still pass, and none more.
#[test]
fn blades_that_only_just_pass_are_kept() {
    let clear = |count: f64| {
        Laid::of(Blade::new(&PropellerDef { count, ..example() }).unwrap()).map(|_| ())
    };
    // The shanks of 14 mm on a hub of 40 mm: eight have room, nine do not
    // (each takes 41 degrees of it).
    assert!(clear(8.0).is_ok());
    assert!(clear(9.0).is_err());
    assert!(clear(1.0).is_ok());
}
