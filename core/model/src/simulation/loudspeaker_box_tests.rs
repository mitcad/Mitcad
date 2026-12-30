// SPDX-License-Identifier: MIT
//! The air of a box on the mock kernel (mitcad#7998), whose closed regions
//! are the boxes between its bodies' sides. What is told from triangles alone
//! is tested in `loudspeaker_air_tests.rs`, the real kernel's regions in
//! `cli.simulation_loudspeaker`.

use super::*;
use crate::kernel::BoundingBox;
use crate::testing::{MockKernel, MockShape};

fn block(name: &str, min: Vec3, max: Vec3) -> MockShape {
    MockShape {
        bounds: Some(BoundingBox { min, max }),
        ..MockShape::imported(name, 6)
    }
}

fn wall(name: &str, shape: &'static MockShape) -> AirBody<'static, MockShape> {
    AirBody {
        name: name.to_owned(),
        shape,
        part: AirPart::Wall,
    }
}

/// A test's shape for as long as the tests run: the input borrows it.
fn kept(shape: MockShape) -> &'static MockShape {
    Box::leak(Box::new(shape))
}

/// A box 200 × 200 × 300 mm outside with 20 mm walls, open at the front
/// (z = 300); its left wall begins `gap` above the back.
fn walls(gap: f64) -> Vec<AirBody<'static, MockShape>> {
    let blocks = [
        ("Back", [-100.0, -100.0, 0.0], [100.0, 100.0, 20.0]),
        ("Left", [-100.0, -100.0, 20.0 + gap], [-80.0, 100.0, 300.0]),
        ("Right", [80.0, -100.0, 20.0], [100.0, 100.0, 300.0]),
        ("Bottom", [-80.0, -100.0, 20.0], [80.0, -80.0, 300.0]),
        ("Top", [-80.0, 80.0, 20.0], [80.0, 100.0, 300.0]),
    ];
    blocks
        .into_iter()
        .map(|(name, min, max)| wall(name, kept(block(name, min, max))))
        .collect()
}

/// A driver as a square plate between two depths, its cone the side that
/// looks to the front.
fn driver(half: f64, z: [f64; 2]) -> (AirBody<'static, MockShape>, AirDriver) {
    let shape = block("Woofer", [-half, -half, z[0]], [half, half, z[1]]);
    (
        AirBody {
            name: "Frame".to_owned(),
            shape: kept(shape),
            part: AirPart::Driver(0),
        },
        AirDriver {
            name: "Woofer".to_owned(),
            cone: vec![ConeFace {
                at: [0.0, 0.0, z[1]],
                normal: [0.0, 0.0, 1.0],
            }],
            closed_back: false,
        },
    )
}

fn measuring() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.measures.set(true);
    kernel
}

fn near(value: f64, wanted: f64, off: f64) {
    assert!((value - wanted).abs() <= off, "{value} is not {wanted}");
}

/// A driver between two chambers, one of them open through a port whose two
/// rims are picked: each side of the cone, the port's ends, the chamber the
/// damping material is in, and volumes without the port's.
#[test]
fn the_regions_become_chambers_and_ports() {
    let kernel = measuring();
    let (frame, woofer) = driver(80.0, [120.0, 140.0]);
    let mut bodies = walls(0.0);
    bodies.push(frame);
    bodies.push(AirBody {
        name: "Wool".to_owned(),
        shape: kept(block("Wool", [-80.0, -80.0, 20.0], [80.0, 80.0, 50.0])),
        part: AirPart::Damping(0),
    });
    let rim = |name: &str, z: f64| kept(block(name, [-80.0, -80.0, z], [80.0, 80.0, z]));
    let (mouth, inner) = (rim("Mouth", 300.0), rim("Inner", 280.0));
    let edge = |shape: &MockShape| {
        let (a, b) = shape.edges[0].clone();
        vec![EdgeName::new(a, b)]
    };
    let edges = [edge(mouth), edge(inner)];
    let input = AirInput {
        bodies,
        drivers: vec![woofer],
        ports: vec![AirPort {
            name: "Port".to_owned(),
            mouth: AirRim {
                shape: mouth,
                edges: &edges[0],
            },
            inner: Some(AirRim {
                shape: inner,
                edges: &edges[1],
            }),
        }],
    };
    let (air, shapes) = find_air(&kernel, &input, &|| false).unwrap();
    // In front 140 mm deep, behind 100 mm: the larger is the first.
    let volumes: Vec<f64> = air.chambers.iter().map(|c| c.volume).collect();
    assert_eq!(volumes, [160.0 * 160.0 * 140.0, 160.0 * 160.0 * 100.0]);
    assert_eq!(
        air.drivers,
        [DriverSides {
            front: AirSide::Chamber(0),
            rear: AirSide::Chamber(1),
        }]
    );
    let port = &air.ports[0];
    assert_eq!(
        (port.from, port.to),
        (AirSide::Chamber(0), AirSide::Outside)
    );
    near(port.length, 20.0, 1e-9);
    near(port.area, 25_600.0, 1e-6);
    assert_eq!(port.out, [0.0, 0.0, 1.0]);
    assert!(air.chambers[0].damping.is_empty());
    let [(material, volume)] = air.chambers[1].damping[..] else {
        panic!("{:?}", air.chambers[1].damping);
    };
    assert_eq!(material, 0);
    near(volume, 160.0 * 160.0 * 30.0, 1e-3);
    assert_eq!((shapes.mouths.len(), shapes.seals.len()), (1, 0));
}

/// 0.4 mm of play around the frame lets the air out: the study closes it and
/// says so.
#[test]
fn a_slit_around_the_frame_counts_as_sealed_and_is_told() {
    let kernel = measuring();
    let (frame, woofer) = driver(79.6, [280.0, 300.0]);
    let mut bodies = walls(0.0);
    bodies.push(frame);
    // Closed only with the sheet over the slit.
    kernel.open_until.set(bodies.len());
    let input = AirInput {
        bodies,
        drivers: vec![woofer],
        ports: Vec::new(),
    };
    let (air, shapes) = find_air(&kernel, &input, &|| false).unwrap();
    assert_eq!(shapes.seals.len(), 1);
    assert_eq!(
        air.drivers,
        [DriverSides {
            front: AirSide::Outside,
            rear: AirSide::Chamber(0),
        }]
    );
    // The widest at the corners.
    near(air.sealed[0].widest, 0.4 * std::f64::consts::SQRT_2, 1e-3);
    assert!(
        air.notes[0].contains("around the frame of Woofer counts as sealed"),
        "{:?}",
        air.notes
    );
}

/// A box whose left wall stands 3 mm off the back is refused, with the
/// place.
#[test]
fn a_leak_is_refused_with_its_place() {
    let kernel = measuring();
    kernel.open_until.set(usize::MAX);
    let (frame, woofer) = driver(80.0, [280.0, 300.0]);
    let mut bodies = walls(3.0);
    bodies.push(frame);
    let input = AirInput {
        bodies,
        drivers: vec![woofer],
        ports: Vec::new(),
    };
    let Err(refused) = find_air(&kernel, &input, &|| false) else {
        panic!("the box is not closed");
    };
    assert!(
        refused.text.contains("leaks behind Woofer") && refused.text.contains("3.0 mm"),
        "{}",
        refused.text
    );
    let at = refused.at.unwrap();
    assert!((-100.0..=-80.0).contains(&at[0]), "{at:?}");
    assert!((20.0..=23.0).contains(&at[2]), "{at:?}");
    near(refused.width.unwrap(), 3.0, 0.05);
}
