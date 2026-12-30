// SPDX-License-Identifier: MIT
//! The air found on triangles (mitcad#7998): tubes, frames in their holes and
//! boxes with a hole, made here of plain prisms, against their own measures.

use super::*;

/// A closed prism between two depths over a flat ring or disc, its axis
/// through `center` along z. `outer` and `inner` run counter-clockwise, point
/// for point beside each other.
fn prism(
    center: [f64; 2],
    outer: &[[f64; 2]],
    inner: Option<&[[f64; 2]]>,
    z: [f64; 2],
) -> Triangulation {
    let n = outer.len() as u32;
    let mut points = Vec::new();
    let mut triangles = Vec::new();
    let mut put = |loop_: &[[f64; 2]], z: f64| {
        points.extend(
            loop_
                .iter()
                .map(|p| [center[0] + p[0], center[1] + p[1], z]),
        );
    };
    put(outer, z[0]);
    put(outer, z[1]);
    let mut quad = |a: u32, b: u32, c: u32, d: u32| {
        triangles.push([a, b, c]);
        triangles.push([a, c, d]);
    };
    for i in 0..n {
        let j = (i + 1) % n;
        quad(i, j, n + j, n + i);
    }
    if let Some(inner) = inner {
        put(inner, z[0]);
        put(inner, z[1]);
        for i in 0..n {
            let j = (i + 1) % n;
            quad(2 * n + j, 2 * n + i, 3 * n + i, 3 * n + j);
            quad(j, i, 2 * n + i, 2 * n + j);
            quad(n + i, n + j, 3 * n + j, 3 * n + i);
        }
    } else {
        for i in 1..n - 1 {
            triangles.push([0, i + 1, i]);
            triangles.push([n, n + i, n + i + 1]);
        }
    }
    let faces = vec![0; triangles.len()];
    Triangulation {
        points,
        triangles,
        faces,
    }
}

fn circle(radius: f64, count: u32) -> Vec<[f64; 2]> {
    (0..count)
        .map(|i| {
            let angle = TAU * f64::from(i) / f64::from(count);
            [radius * angle.cos(), radius * angle.sin()]
        })
        .collect()
}

fn square(half: f64) -> Vec<[f64; 2]> {
    vec![[-half, -half], [half, -half], [half, half], [-half, half]]
}

/// The square around as many points as a circle has: a wall with a round
/// hole.
fn square_around(half: f64, count: u32) -> Vec<[f64; 2]> {
    circle(1.0, count)
        .into_iter()
        .map(|[x, y]| {
            let grow = half / x.abs().max(y.abs());
            [x * grow, y * grow]
        })
        .collect()
}

fn block(low: Vec3, high: Vec3) -> Triangulation {
    let half = [(high[0] - low[0]) / 2.0, (high[1] - low[1]) / 2.0];
    let around = [
        [-half[0], -half[1]],
        [half[0], -half[1]],
        [half[0], half[1]],
        [-half[0], half[1]],
    ];
    let center = [(high[0] + low[0]) / 2.0, (high[1] + low[1]) / 2.0];
    prism(center, &around, None, [low[2], high[2]])
}

/// A box of 200 × 200 × 300 mm outside with 20 mm walls, standing on z = 0,
/// its front (at z = 300) the bodies of `front`.
fn boxed(front: Vec<Triangulation>) -> Vec<Triangulation> {
    let mut out = vec![
        block([-100.0, -100.0, 0.0], [100.0, 100.0, 20.0]),
        block([-100.0, -100.0, 20.0], [-80.0, 100.0, 280.0]),
        block([80.0, -100.0, 20.0], [100.0, 100.0, 280.0]),
        block([-80.0, -100.0, 20.0], [80.0, -80.0, 280.0]),
        block([-80.0, 80.0, 20.0], [80.0, 100.0, 280.0]),
    ];
    out.extend(front);
    out
}

fn refs(bodies: &[Triangulation]) -> Vec<&Triangulation> {
    bodies.iter().collect()
}

fn near(value: f64, wanted: f64, off: f64) {
    assert!((value - wanted).abs() <= off, "{value} is not {wanted}");
}

/// A tube of 20 mm radius, 120 mm into the box from its outer face: its own
/// length, the polygon's area and their volume.
#[test]
fn a_straight_port_is_followed_to_its_inner_end() {
    let count = 64;
    let hole = circle(20.0, count);
    let front = prism(
        [0.0; 2],
        &square_around(100.0, count),
        Some(&hole),
        [280.0, 300.0],
    );
    let tube = prism([0.0; 2], &circle(23.0, count), Some(&hole), [180.0, 280.0]);
    let bodies = boxed(vec![front, tube]);
    let rim: Vec<Vec3> = hole.iter().map(|p| [p[0], p[1], 300.0]).collect();
    let mouth = mouth_plane(&rim, 0.01).unwrap();
    let area = 0.5 * f64::from(count) * 400.0 * (TAU / f64::from(count)).sin();
    near(mouth.area, area, 1e-6);
    let found = passage(&refs(&bodies), &mouth).unwrap();
    assert_eq!(found.inward, [0.0, 0.0, -1.0]);
    near(found.length, 120.0, 0.01);
    near(found.even_length, 120.0, 0.01);
    near(found.area, area, 1e-3);
    near(found.volume, area * 120.0, area * 0.02);
    // The back wall is 160 mm behind the end, four diameters.
    assert_eq!(found.wall_behind, None);

    // A slot of 150 × 12 mm, whose ends are more than three radii of a round
    // mouth as large away.
    let slot = |x: f64, y: f64| [[-x, -y], [x, -y], [x, y], [-x, y]];
    let hole = slot(75.0, 6.0);
    let front = prism([0.0; 2], &square(100.0), Some(&hole), [280.0, 300.0]);
    let duct = prism([0.0; 2], &slot(78.0, 9.0), Some(&hole), [180.0, 280.0]);
    let rim: Vec<Vec3> = hole.iter().map(|p| [p[0], p[1], 300.0]).collect();
    let mouth = mouth_plane(&rim, 0.01).unwrap();
    let found = passage(&refs(&boxed(vec![front, duct])), &mouth).unwrap();
    near(found.length, 120.0, 0.01);
    near(found.area, 1_800.0, 1e-6);
}

/// A tube whose second half is wider by √1.5 in radius moves less air by
/// weight: half of it counts by the ratio of the areas, and one that ends
/// 15 mm before the back wall says so.
#[test]
fn a_wider_part_and_a_wall_behind_a_port_are_told() {
    let count = 64;
    let (narrow, wide) = (circle(20.0, count), circle(20.0 * 1.5f64.sqrt(), count));
    let around = square_around(100.0, count);
    let front = prism([0.0; 2], &around, Some(&narrow), [280.0, 300.0]);
    let outside = circle(30.0, count);
    let one = prism([0.0; 2], &outside, Some(&narrow), [170.0, 280.0]);
    let other = prism([0.0; 2], &outside, Some(&wide), [35.0, 170.0]);
    let bodies = boxed(vec![front, one, other]);
    let rim: Vec<Vec3> = narrow.iter().map(|p| [p[0], p[1], 300.0]).collect();
    let found = passage(&refs(&bodies), &mouth_plane(&rim, 0.01).unwrap()).unwrap();
    near(found.length, 265.0, 0.01);
    near(found.even_length, 130.0 + 135.0 / 1.5, 1.0);
    near(found.wall_behind.unwrap(), 15.0, 0.02);
}

#[test]
fn a_rim_that_leads_nowhere_is_refused() {
    let bodies = boxed(vec![block([-100.0, -100.0, 280.0], [100.0, 100.0, 300.0])]);
    // The front's own outline.
    let rim: Vec<Vec3> = square(100.0).iter().map(|p| [p[0], p[1], 300.0]).collect();
    let error = passage(&refs(&bodies), &mouth_plane(&rim, 0.01).unwrap()).unwrap_err();
    assert!(error.contains("nothing leads in"), "{error}");
    let bent = [
        [0.0; 3],
        [10.0, 0.0, 0.0],
        [10.0, 10.0, 3.0],
        [0.0, 10.0, 0.0],
    ];
    assert!(mouth_plane(&bent, 0.01).unwrap_err().contains("one plane"));
}

/// A frame let into the wall with 0.4 mm of play all round is closed by a
/// flat ring that ends in both; with 2 mm of play nothing closes it.
#[test]
fn play_around_a_frame_in_its_recess_is_closed_by_a_ring() {
    let count = 48;
    let axes = Axes::along([0.0, 0.0, 300.0], [0.0, 0.0, 1.0]).unwrap();
    for (play, sealed) in [(0.4, true), (2.0, false)] {
        let hole = circle(60.0 + play, count);
        let front = prism(
            [0.0; 2],
            &square_around(100.0, count),
            Some(&hole),
            [280.0, 300.0],
        );
        let frame = prism([0.0; 2], &circle(60.0, count), None, [270.0, 300.0]);
        let found = seal(&[&frame], &[&front], &axes);
        assert_eq!(found.is_some(), sealed, "{found:?}");
        let Some(Seal::Ring {
            axes: own,
            outer,
            inner,
            widest,
        }) = found
        else {
            continue;
        };
        near(widest, play, 1e-3);
        // Inside the wall's thickness, and in both materials.
        assert!((280.0..300.0).contains(&own.origin[2]), "{own:?}");
        let cosine = (PI / f64::from(count)).cos();
        for p in &outer {
            assert!(p[0].hypot(p[1]) > (60.0 + play) * cosine + 0.3, "{p:?}");
        }
        for p in &inner {
            assert!(p[0].hypot(p[1]) < 60.0 - 0.3, "{p:?}");
        }
    }
}

/// A square frame that lies 0.3 mm off the wall over a round hole: no ring
/// closes it, a round wall between the hole and the frame's edge does.
#[test]
fn a_gap_under_a_frame_is_closed_by_a_round_wall() {
    let count = 48;
    let axes = Axes::along([0.0, 0.0, 300.0], [0.0, 0.0, 1.0]).unwrap();
    let front = prism(
        [0.0; 2],
        &square_around(100.0, count),
        Some(&circle(50.0, count)),
        [280.0, 300.0],
    );
    let flange = prism([0.0; 2], &square(65.0), None, [300.3, 304.0]);
    let Some(Seal::Collar {
        radius,
        from,
        to,
        widest,
        ..
    }) = seal(&[&flange], &[&front], &axes)
    else {
        panic!("no round wall was found");
    };
    near(widest, 0.3, 1e-6);
    assert!((50.0..65.0).contains(&radius), "{radius}");
    // Depths from the front face, outwards: from the wall into the flange.
    assert!(from < 0.0 && to > 0.3 && to < 4.0, "{from} {to}");
}

/// The place of a hole of 12 mm in a side wall is found from inside the box,
/// and a joint open by 0.2 mm; a closed box has none.
#[test]
fn the_place_where_a_box_leaks_is_found() {
    let inside = [10.0, 5.0, 150.0];
    let lid = || block([-100.0, -100.0, 280.0], [100.0, 100.0, 300.0]);
    let whole = boxed(vec![lid()]);
    assert_eq!(leak(&refs(&whole), inside), None);

    let count = 32;
    let holed = prism(
        [0.0; 2],
        &square_around(100.0, count),
        Some(&circle(6.0, count)),
        [280.0, 300.0],
    );
    let found = leak(&refs(&boxed(vec![holed])), inside).unwrap();
    assert!(found.at[0].hypot(found.at[1]) < 0.1, "{found:?}");
    assert!((275.0..305.0).contains(&found.at[2]), "{found:?}");
    // A round hole of 32 flat sides: the ball touches their middles.
    near(found.width, 12.0 * (PI / 32.0).cos(), 0.01);

    let lifted = block([-100.0, -100.0, 280.2], [100.0, 100.0, 300.0]);
    let found = leak(&refs(&boxed(vec![lifted])), inside).unwrap();
    near(found.at[2], 280.1, 0.11);
    near(found.width, 0.2, 0.01);
}

#[test]
fn a_point_is_in_the_material_or_in_the_air() {
    let tube = prism(
        [0.0; 2],
        &circle(30.0, 24),
        Some(&circle(20.0, 24)),
        [0.0, 50.0],
    );
    assert!(super::inside(&tube, [25.0, 0.0, 10.0]));
    assert!(!super::inside(&tube, [0.0, 0.0, 10.0]));
    assert!(!super::inside(&tube, [25.0, 0.0, 60.0]));
}
