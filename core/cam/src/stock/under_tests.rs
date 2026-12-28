// SPDX-License-Identifier: MIT
//! An undercut tool's head against the stock beside a wall: a plate 10 mm
//! thick that ends at X0, its top at Z0.

use super::*;

/// A plate from X-20 to 0, its triangles up and down only.
fn plate(top: f64, x: [f64; 2]) -> TriMesh {
    let corner = |x: f64, y: f64, z: f64| [x, y, z];
    let mut mesh = TriMesh::default();
    for z in [-10.0, top] {
        let base = mesh.vertices.len() as u32;
        mesh.vertices.extend([
            corner(x[0], -20.0, z),
            corner(x[1], -20.0, z),
            corner(x[1], 20.0, z),
            corner(x[0], 20.0, z),
        ]);
        mesh.triangles
            .extend([[base, base + 1, base + 2], [base, base + 2, base + 3]]);
    }
    mesh
}

fn grid() -> Grid {
    Grid::covering([-20.0, -20.0], [20.0, 20.0], 0.1)
}

/// The stock up to Z0 as far as `x`, cut away beyond it.
fn stock(x: f64) -> HeightMap {
    let mut map = HeightMap::flat(grid(), -10.0, 0.0);
    for j in 0..map.grid.ny {
        for i in 0..map.grid.nx {
            if map.grid.x(i) > x + 1e-9 {
                let k = map.grid.index(i, j);
                map.z[k] = -10.0;
            }
        }
    }
    map
}

fn ball(radius: f64, neck: f64) -> Undercut {
    Undercut {
        radius,
        neck_from: radius + (radius * radius - neck * neck).sqrt(),
        neck,
        shank_from: 60.0,
        shank: radius,
        side: None,
    }
}

/// Along the wall with the axis at `x`, the ball's center `under` below the
/// plate's underside.
fn along(x: f64, radius: f64, under: f64) -> Vec<Move> {
    let z = -10.0 - under - radius;
    let line = |y: f64| Move::Line {
        to: [x, y, z],
        feed: 100.0,
    };
    vec![line(-10.0), line(10.0)]
}

fn meets(stock: &HeightMap, head: &Undercut, moves: &[Move]) -> bool {
    let part = plate(0.0, [-20.0, 0.0]);
    let part = wider_top(grid(), BESIDE, &[&part]);
    head_meets(stock, &part, head, moves).unwrap()
}

/// 3 mm left on the wall: the neck of the 20 mm ball stays 0.8 mm off it,
/// the ball stands over 2 mm higher than the underside in it.
#[test]
fn stock_the_neck_passes_is_met_by_the_head() {
    let moves = along(6.8, 10.0, 7.3);
    assert!(meets(&stock(3.0), &ball(10.0, 3.0), &moves));
    assert!(!meets(&stock(0.0), &ball(10.0, 3.0), &moves));
}

/// The usual stock to leave with a small tool, and the edge's own rounding.
#[test]
fn half_a_millimetre_is_met_and_a_grid_s_rounding_is_not() {
    let moves = along(2.85, 4.0, 2.7);
    assert!(meets(&stock(0.5), &ball(4.0, 2.0), &moves));
    assert!(!meets(&stock(0.1), &ball(4.0, 2.0), &moves));
}

#[test]
fn a_head_wholly_under_the_stock_meets_nothing() {
    assert!(!meets(
        &stock(3.0),
        &ball(10.0, 0.0),
        &along(12.0, 10.0, 10.5)
    ));
}

/// Stock on a lower step of the part, in the way of a head over it.
#[test]
fn stock_on_a_step_under_the_head_is_met() {
    let step = plate(-8.0, [0.0, 20.0]);
    let part = wider_top(grid(), BESIDE, &[&plate(0.0, [-20.0, 0.0]), &step]);
    let line = |y: f64| Move::Line {
        to: [6.0, y, -6.0],
        feed: 100.0,
    };
    let moves = [line(-5.0), line(5.0)];
    let head = ball(2.0, 1.0);
    for (left, met) in [(-8.0, false), (-5.0, true)] {
        let mut map = stock(0.0);
        for z in map.z.iter_mut().filter(|z| **z < 0.0) {
            *z = left;
        }
        assert_eq!(head_meets(&map, &part, &head, &moves).unwrap(), met);
    }
}

#[test]
fn a_cancel_stops_the_look() {
    let part = wider_top(grid(), BESIDE, &[]);
    let _stop = crate::stop::stop_when(Some(std::sync::Arc::new(|| true)));
    let moves = along(6.8, 10.0, 7.3);
    assert!(head_meets(&stock(3.0), &part, &ball(10.0, 3.0), &moves).is_err());
}
