// SPDX-License-Identifier: MIT
//! Bodies the cells are too coarse for are not told as checked, by name,
//! though the box around all bodies has cells enough: on one to two cells a
//! ball's drag is 27 to 75 % over Clift, Grace and Weber's. And no cell on a
//! body's face is left as air.

use mitcad_flow::lattice::{Q, opposite};
use mitcad_flow::{Detail, Numbers, Problem, Tunnel};

use crate::common::{Body, block, sphere, wind};

/// A ring of round wire about the wind.
fn ring(diameter: f64, wire: f64) -> Body {
    const ALONG: usize = 96;
    const ROUND: usize = 16;
    let at = |i: usize, j: usize| {
        let along = std::f64::consts::TAU * (i % ALONG) as f64 / ALONG as f64;
        let round = std::f64::consts::TAU * (j % ROUND) as f64 / ROUND as f64;
        let radius = 0.5 * (diameter - wire) + 0.5 * wire * round.cos();
        [
            0.5 * wire * round.sin(),
            radius * along.cos(),
            radius * along.sin(),
        ]
    };
    let mut out = Body::new();
    for i in 0..ALONG {
        for j in 0..ROUND {
            let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
            out.extend([[a, b, c], [a, c, d]]);
        }
    }
    // Counter-clockwise seen from outside.
    let volume: f64 = out
        .iter()
        .map(|[a, b, c]| mitcad_vec3::dot(*a, mitcad_vec3::cross(*b, *c)))
        .sum();
    if volume < 0.0 {
        out.iter_mut().for_each(|t| t.swap(1, 2));
    }
    out
}

fn numbers(bodies: Vec<Body>, length: f64, cells: f64) -> Numbers {
    let problem = Problem {
        bodies,
        ..wind(Body::new(), length, 90.0, cells)
    };
    Tunnel::new(&problem).expect("a tunnel").numbers
}

#[test]
fn a_body_of_a_cell_or_two_is_not_checked() {
    let names = ["Frame".to_owned(), "Bead".to_owned()];
    // Three beads of 2 mm at the corners of a triangle of 100 mm: 1.5 cells.
    let beads = [[0.0, 0.0, 0.0], [0.0, 100.0, 0.0], [0.0, 50.0, 86.6]];
    let beads = numbers(beads.map(|at| sphere(2.0, at)).to_vec(), 88.6, 64.0);
    assert!(!beads.checked && beads.thin == Some(0));
    // A wire ring of 80 mm, the wire 1.5 mm: 1.2 cells.
    let wire = numbers(vec![ring(80.0, 1.5)], 80.0, 64.0);
    assert!(!wire.checked && wire.thin == Some(0));
    let said = wire.warning(&names).expect("a warning");
    assert!(
        said.starts_with("Not checked: Frame is only a few cells thick"),
        "{said}"
    );
    // A plate of 0.1 mm along the wind: 0.1 cells.
    let plate = numbers(vec![block([0.0; 3], [100.0, 60.0, 0.1])], 60.0, 64.0);
    assert!(!plate.checked && plate.thin == Some(0));
    // A small ball beside a large one: 6 cells of its own.
    let two = numbers(
        vec![sphere(100.0, [0.0; 3]), sphere(9.4, [0.0, 58.0, 0.0])],
        100.0,
        64.0,
    );
    assert!(!two.checked && two.thin == Some(1));
    let said = two.warning(&names).expect("a warning");
    assert!(said.contains("Bead"), "{said}");
}

/// Every check holds the drag to published values at Reynolds numbers of 20 (a
/// rod, Schaefer and Turek 1996) and 100 (a ball, Johnson and Patel 1999; a long
/// bar, arXiv 1901.08766). No case above 100 or below 20 runs in it.
#[test]
fn only_the_range_of_the_cases_that_run_is_checked() {
    let at = |reynolds: f64| {
        let ball = wind(sphere(100.0, [0.0; 3]), 100.0, reynolds, 40.0);
        Tunnel::new(&ball).expect("a tunnel").numbers
    };
    for reynolds in [20.0, 60.0, 100.0] {
        assert!(at(reynolds).checked, "{reynolds}");
    }
    for reynolds in [10.0, 19.0, 101.0, 192.0, 300.0, 1000.0] {
        let numbers = at(reynolds);
        assert!(!numbers.checked, "{reynolds}");
        assert_eq!(
            numbers.warning(&[]).as_deref(),
            Some(mitcad_flow::results::NOT_CHECKED)
        );
    }
}

#[test]
fn a_body_the_cells_resolve_is_checked() {
    let checked = |body: Body, cells: f64| {
        let numbers = numbers(vec![body], 100.0, cells);
        assert!(numbers.checked, "{numbers:?}");
        assert_eq!(numbers.warning(&[]), None);
    };
    checked(sphere(100.0, [0.0; 3]), 24.0);
    checked(block([0.0; 3], [100.0; 3]), 10.0);
    checked(ring(100.0, 36.0), 24.0);
    // A closed hollow inside does not count, however thin the wall: the air
    // meets the outside only.
    let mut hollow = block([0.0; 3], [100.0; 3]);
    hollow.extend(
        block([2.0; 3], [98.0; 3])
            .into_iter()
            .map(|[a, b, c]| [a, c, b]),
    );
    checked(hollow, 24.0);
}

/// Half the length and half the height of this block are odd multiples of half a
/// cell: its rear and top faces lie on cells' middles. At this place rounding
/// left a row of 40 cells as air between two walls at no distance. By hand each
/// gives a face of `A` cells a drag coefficient of 80 / A too much: 1.8 here, on
/// about 1.
#[test]
fn no_cell_on_a_face_is_shut_in() {
    for at in [[7.3, 11.1, -2.7], [0.0; 3]] {
        let size = [15.0, 40.0, 45.0];
        let body = block(at, [0, 1, 2].map(|d| at[d] + size[d]));
        let problem = Problem {
            detail: Detail::Quick,
            ..wind(body, 40.0, 90.0, 40.0)
        };
        let tank = Tunnel::new(&problem)
            .expect("a tunnel")
            .tank()
            .expect("a tank");
        let shut = tank
            .levels
            .iter()
            .flat_map(|level| &level.walls)
            .filter(|wall| {
                let on = |i: usize| (0.0..1e-6).contains(&wall.q[i]);
                (0..Q / 2).any(|i| on(i) && on(opposite(i)))
            })
            .count();
        assert_eq!(shut, 0, "at {at:?}");
    }
}
