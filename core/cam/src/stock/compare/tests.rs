// SPDX-License-Identifier: MIT
//! Comparing the stock with the part (simulation S6): wall and slope
//! stock read their true thickness, gouges their depth, undercuts are not
//! judged, the nearest search is exact, and updating only the changed
//! nodes gives what a fresh comparison gives.

use super::*;
use crate::stock::{Cutter, Grid, HeightMap};
use crate::tool::Tool;

/// A box, its triangles facing out.
fn add_box(mesh: &mut TriMesh, min: P3, max: P3) {
    let o = mesh.vertices.len() as u32;
    for k in 0..8 {
        mesh.vertices.push([
            if k & 1 == 0 { min[0] } else { max[0] },
            if k & 2 == 0 { min[1] } else { max[1] },
            if k & 4 == 0 { min[2] } else { max[2] },
        ]);
    }
    for t in [
        [0, 2, 3],
        [0, 3, 1],
        [4, 5, 7],
        [4, 7, 6],
        [0, 1, 5],
        [0, 5, 4],
        [2, 6, 7],
        [2, 7, 3],
        [0, 4, 6],
        [0, 6, 2],
        [1, 3, 7],
        [1, 7, 5],
    ] {
        mesh.triangles.push(t.map(|i| o + i));
    }
}

fn boxes(list: &[(P3, P3)]) -> TriMesh {
    let mut mesh = TriMesh {
        vertices: Vec::new(),
        triangles: Vec::new(),
    };
    for (a, b) in list {
        add_box(&mut mesh, *a, *b);
    }
    mesh
}

/// A wedge over 0..10 in X and Y whose top is the 45° slope z = x.
fn wedge() -> TriMesh {
    TriMesh {
        vertices: vec![
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 0.0, 10.0],
            [0.0, 10.0, 0.0],
            [10.0, 10.0, 0.0],
            [10.0, 10.0, 10.0],
        ],
        triangles: vec![
            [0, 1, 2],
            [3, 5, 4],
            [0, 3, 4],
            [0, 4, 1],
            [1, 4, 5],
            [1, 5, 2],
            [0, 2, 5],
            [0, 5, 3],
        ],
    }
}

fn grid(min: f64, max: f64, step: f64) -> Grid {
    Grid::covering([min, min], [max, max], step)
}

fn node(g: &Grid, x: f64, y: f64) -> usize {
    let (i, j) = g.nearest(x, y).expect("on the grid");
    g.index(i, j)
}

#[test]
fn wall_stock_reads_its_thickness_not_the_walls_height() {
    // A 40 x 40 boss 10 high on a stock from -10 to 50, cut to its bottom
    // except a band of 0.5 round the boss (wall stock) and the boss's top.
    let part = PartDistance::new(
        &boxes(&[([0.0, 0.0, 0.0], [40.0, 40.0, 10.0])]),
        grid(-10.0, 50.0, 0.1),
    );
    let g = part.grid;
    let mut stock = HeightMap::flat(g, 0.0, 10.0);
    for k in 0..g.nodes() {
        let (x, y) = (g.x(k % g.nx), g.y(k / g.nx));
        let out = (-x)
            .max(x - 40.0)
            .max(0.0)
            .hypot((-y).max(y - 40.0).max(0.0));
        if out > 0.5 + 1e-9 {
            stock.z[k] = 0.0;
        }
    }
    let mut cmp = Comparison::new(&part, REACH);
    cmp.update(&part, &stock, REACH);
    // In the band, beside the wall: as far as the wall (the vertical
    // reading says 10).
    let k = node(&g, -0.5, 20.0);
    assert!(
        (cmp.reading(k).unwrap() - 0.5).abs() < 1e-9,
        "{:?}",
        cmp.reading(k)
    );
    let k = node(&g, 40.3, 20.0);
    assert!((cmp.reading(k).unwrap() - 0.3).abs() < 1e-9);
    // On the boss: none. Cut to the bottom beside: no material.
    assert!(cmp.reading(node(&g, 20.0, 20.0)).unwrap().abs() < 1e-9);
    assert_eq!(cmp.reading(node(&g, -5.0, 20.0)), None);
    let classes = cmp.classes(&part, 0.5, TOLERANCE);
    assert_eq!(classes[node(&g, -0.5, 20.0)], Class::Within as u8);
    assert_eq!(classes[node(&g, 20.0, 20.0)], Class::Over as u8);
    assert_eq!(classes[node(&g, -5.0, 20.0)], Class::Cut as u8);
    let report = cmp.report(&part, 0.0, TOLERANCE);
    assert_eq!(report.worst_gouge, None);
    let worst = report.worst_left.unwrap();
    assert!((worst.thickness - 0.5).abs() < 1e-9, "{worst:?}");
}

#[test]
fn slope_stock_reads_its_thickness_square_to_the_slope() {
    let part = PartDistance::new(&wedge(), grid(0.0, 10.0, 0.25));
    let g = part.grid;
    // Half a millimetre square to the 45° slope: 0.707 above it.
    let up = 0.5 * 2f64.sqrt();
    let stock = HeightMap {
        grid: g,
        bottom: 0.0,
        z: (0..g.nodes()).map(|k| g.x(k % g.nx) + up).collect(),
    };
    let mut cmp = Comparison::new(&part, REACH);
    cmp.update(&part, &stock, REACH);
    for (x, y) in [(2.0, 5.0), (5.0, 3.0), (7.5, 7.5)] {
        let d = cmp.reading(node(&g, x, y)).unwrap();
        assert!((d - 0.5).abs() < 1e-9, "at {x}, {y}: {d}");
    }
    assert_eq!(
        cmp.classes(&part, 0.5, TOLERANCE)[node(&g, 5.0, 5.0)],
        Class::Within as u8
    );
}

#[test]
fn a_gouge_reads_its_depth_and_place() {
    let part = PartDistance::new(
        &boxes(&[([0.0, 0.0, 0.0], [40.0, 40.0, 10.0])]),
        grid(0.0, 40.0, 0.5),
    );
    let g = part.grid;
    let mut stock = HeightMap::flat(g, 0.0, 10.0);
    stock.z[node(&g, 20.0, 15.0)] = 9.7;
    let mut cmp = Comparison::new(&part, REACH);
    cmp.update(&part, &stock, REACH);
    assert!((cmp.reading(node(&g, 20.0, 15.0)).unwrap() + 0.3).abs() < 1e-9);
    let report = cmp.report(&part, 0.0, TOLERANCE);
    let worst = report.worst_gouge.unwrap();
    assert!((worst.thickness - 0.3).abs() < 1e-9);
    assert_eq!(worst.at, [20.0, 15.0, 9.7]);
    assert!((report.area_gouge - g.cell_area()).abs() < 1e-9);
    // Within the tolerance it is none.
    stock.z[node(&g, 20.0, 15.0)] = 9.97;
    cmp.update(&part, &stock, REACH);
    assert_eq!(cmp.report(&part, 0.0, TOLERANCE).worst_gouge, None);
}

#[test]
fn a_column_cut_through_the_part_is_a_deep_gouge_but_a_walls_foot_is_none() {
    // A plate 20 x 20 x 5 standing on 2 mm more stock below it.
    let part = PartDistance::new(
        &boxes(&[([0.0, 0.0, 2.0], [20.0, 20.0, 7.0])]),
        grid(-5.0, 25.0, 0.5),
    );
    let g = part.grid;
    let bottom = 0.0;
    // Cut to the stock's bottom in the middle of the plate: 2.5 deep at
    // least (its middle), not "on the plate's underside".
    let mid = part
        .reading_at_node(node(&g, 10.0, 10.0), bottom, bottom, REACH)
        .unwrap();
    assert!(mid <= -2.5 + 1e-9, "{mid}");
    // Cut to the plate's underside on its edge: the wall's foot, no gouge.
    let edge = part
        .reading_at_node(node(&g, 0.0, 10.0), 2.0, bottom, REACH)
        .unwrap();
    assert!(edge.abs() < 1e-9, "{edge}");
    // Beside it, cut to the bottom: no material.
    assert_eq!(
        part.reading_at_node(node(&g, -2.0, 10.0), bottom, bottom, REACH),
        None
    );
}

#[test]
fn an_overhang_is_not_judged_but_steps_and_wall_feet_are() {
    // A T: a 10 x 10 stem 6 high under a 30 x 30 cap from 6 to 8; beside
    // it a step (a block 10 high next to one 4 high); then a hole inside
    // a block (a void: cavity faces looking in).
    let mesh = boxes(&[
        ([10.0, 10.0, 0.0], [20.0, 20.0, 6.0]),
        ([0.0, 0.0, 6.0], [30.0, 30.0, 8.0]),
        ([40.0, 0.0, 0.0], [50.0, 30.0, 10.0]),
        ([50.0, 0.0, 0.0], [60.0, 30.0, 4.0]),
    ]);
    let part = PartDistance::new(&mesh, Grid::covering([-5.0, -5.0], [65.0, 35.0], 1.0));
    let g = part.grid;
    let judged = |x: f64, y: f64| part.columns[node(&g, x, y)].judged;
    assert!(!judged(5.0, 5.0), "under the cap");
    assert!(!judged(25.0, 15.0), "under the cap");
    assert!(judged(15.0, 15.0), "over the stem");
    assert!(judged(45.0, 15.0) && judged(55.0, 15.0), "the step");
    assert!(judged(50.0, 15.0), "on the step's wall line");
    assert!(judged(-2.0, 15.0), "beside the part");
    // The same with the triangles wound the other way.
    let mut inside_out = mesh.clone();
    for t in &mut inside_out.triangles {
        t.swap(1, 2);
    }
    let flipped = PartDistance::new(&inside_out, g);
    assert_eq!(
        flipped.columns.iter().map(|c| c.judged).collect::<Vec<_>>(),
        part.columns.iter().map(|c| c.judged).collect::<Vec<_>>()
    );
    // Counted in the report, never as material left or clean.
    let stock = HeightMap::flat(g, 0.0, 8.0);
    let mut cmp = Comparison::new(&part, REACH);
    cmp.update(&part, &stock, REACH);
    let report = cmp.report(&part, 0.0, TOLERANCE);
    let expected = part.columns.iter().filter(|c| !c.judged).count() as f64 * g.cell_area();
    assert!(expected > 400.0);
    assert!((report.area_not_judged - expected).abs() < 1e-9);
    assert_eq!(
        cmp.classes(&part, 0.0, TOLERANCE)[node(&g, 5.0, 5.0)],
        Class::NotJudged as u8
    );
    // A hole inside a block: its column is not judged either.
    let mut void = boxes(&[([0.0, 0.0, 0.0], [10.0, 10.0, 10.0])]);
    let mut hole = boxes(&[([3.0, 3.0, 3.0], [7.0, 7.0, 7.0])]);
    for t in &mut hole.triangles {
        t.swap(1, 2);
    }
    let o = void.vertices.len() as u32;
    void.vertices.extend(hole.vertices);
    void.triangles
        .extend(hole.triangles.iter().map(|t| t.map(|i| i + o)));
    let part = PartDistance::new(&void, grid(0.0, 10.0, 0.5));
    assert!(!part.columns[node(&part.grid, 5.0, 5.0)].judged);
    assert!(part.columns[node(&part.grid, 1.0, 5.0)].judged);
}

/// A small random number generator (the tests' own, repeatable).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[test]
fn the_nearest_search_is_exact() {
    let mut mesh = boxes(&[
        ([10.0, 10.0, 0.0], [20.0, 20.0, 6.0]),
        ([0.0, 0.0, 6.0], [30.0, 30.0, 8.0]),
        ([40.0, 0.0, 0.0], [50.0, 30.0, 10.0]),
    ]);
    let w = wedge();
    let o = mesh.vertices.len() as u32;
    mesh.vertices
        .extend(w.vertices.iter().map(|v| [v[0] + 60.0, v[1] + 5.0, v[2]]));
    mesh.triangles
        .extend(w.triangles.iter().map(|t| t.map(|i| i + o)));
    let part = PartDistance::new(&mesh, Grid::covering([-5.0, -5.0], [75.0, 35.0], 0.5));
    let all: Vec<[P3; 3]> = mesh
        .triangles
        .iter()
        .map(|t| t.map(|i| mesh.vertices[i as usize]))
        .collect();
    let mut rng = Lcg(7);
    for _ in 0..3000 {
        let p = [
            rng.next() * 100.0 - 15.0,
            rng.next() * 60.0 - 15.0,
            rng.next() * 30.0 - 10.0,
        ];
        let brute = all
            .iter()
            .map(|t| triangle_distance2(p, t))
            .fold(f64::INFINITY, f64::min)
            .sqrt();
        let found = part.nearest(p, 1000.0);
        assert!((found - brute).abs() < 1e-9, "{p:?}: {found} vs {brute}");
        // Capped at the reach.
        assert!((part.nearest(p, 2.0) - brute.min(2.0)).abs() < 1e-9);
    }
}

#[test]
fn updating_the_changed_nodes_gives_a_fresh_comparison() {
    let part = PartDistance::new(
        &boxes(&[([5.0, 5.0, 0.0], [25.0, 25.0, 8.0])]),
        grid(0.0, 30.0, 0.25),
    );
    let g = part.grid;
    let mut stock = HeightMap::flat(g, 0.0, 10.0);
    let cutter = Cutter::of(&Tool::flat_end_mill(1, 6.0));
    let mut cmp = Comparison::new(&part, REACH);
    let mut measured = Vec::new();
    for (a, b) in [
        ([0.0, 2.0, 8.5], [30.0, 2.0, 8.5]),
        ([2.0, 2.0, 7.9], [2.0, 28.0, 7.9]),
        ([15.0, 15.0, 9.0], [15.0, 15.0, 7.5]),
        ([10.0, 20.0, 8.0], [28.0, 20.0, 8.0]),
    ] {
        stock.cut_line(&cutter, a, b);
        measured.push(cmp.update(&part, &stock, REACH));
        let mut fresh = Comparison::new(&part, REACH);
        fresh.update(&part, &stock, REACH);
        for k in 0..g.nodes() {
            assert_eq!(cmp.reading(k), fresh.reading(k), "node {k}");
        }
        assert_eq!(
            cmp.report(&part, 0.0, TOLERANCE),
            fresh.report(&part, 0.0, TOLERANCE)
        );
    }
    assert_eq!(measured[0], g.nodes());
    assert!(
        measured[1..].iter().all(|&m| m < g.nodes() / 2),
        "{measured:?}"
    );
}

#[test]
fn stock_to_model_reads_between_the_nodes() {
    let part = PartDistance::new(&wedge(), grid(0.0, 10.0, 1.0));
    // Half a millimetre square to the slope, off the nodes.
    let up = 0.5 * 2f64.sqrt();
    let (d, judged) = part.stock_to_model([4.37, 6.11, 4.37 + up], 0.0, REACH);
    assert!(judged);
    assert!((d.unwrap() - 0.5).abs() < 1e-9);
    // Under the slope: into the part.
    let (d, _) = part.stock_to_model([4.37, 6.11, 4.37 - up], 0.0, REACH);
    assert!(d.unwrap() < -0.49);
}

#[test]
fn accuracy_is_half_the_coarser_step() {
    let g = Grid::covering([0.0, 0.0], [10.0, 5.0], 0.2);
    for step in [[0.2, 0.3], [0.3, 0.2]] {
        let a = accuracy(&Grid { step, ..g });
        assert!((a - 0.15).abs() < 1e-9, "{step:?}: {a}");
    }
}

#[test]
fn class_runs_count_and_skip_the_unchanged() {
    assert_eq!(class_runs(&[1, 1, 2, 0, 0, 0]), vec![1, 2, 2, 1, 0, 3]);
    assert_eq!(
        class_runs_since(&[1, 1, 2, 2, 0, 4], &[1, 1, 1, 2, 0, 0]),
        vec![0, -2, 2, 1, 0, -2, 4, 1]
    );
}

/// Cancel is asked for before every piece of the work, on every thread:
/// pressed at the fourth question, three pieces were measured.
#[test]
fn a_cancel_stops_the_measuring_between_its_pieces() {
    use std::sync::Arc;

    let mesh = wedge();
    let g = grid(0.0, 10.0, 0.05);
    assert!(g.nodes() > 4 * 4096);
    let questions = AtomicUsize::new(0);
    let stop = crate::stop::stop_when(Some(Arc::new(move || {
        questions.fetch_add(1, Ordering::Relaxed) >= 3
    })));
    let part = PartDistance::new(&mesh, g);
    assert_eq!(part.columns.len(), 3 * 4096);
    drop(stop);
    // Nobody asks any more: whole again.
    assert_eq!(PartDistance::new(&mesh, g).columns.len(), g.nodes());
}
