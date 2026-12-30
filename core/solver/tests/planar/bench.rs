// SPDX-License-Identifier: MIT
//! Timing of larger sketches. Ignored by default; run in release:
//! `cargo test --release -p mitcad-solver --test planar -- bench:: --ignored --nocapture`

use crate::common::*;
use mitcad_solver::Constraint::*;
use mitcad_solver::{ConstraintId, PointId, System};
use std::time::Instant;

/// `n` rectangles in a chain (one connected component): `4 n` lines and
/// points and `8 n - 1` constraints, fully constrained.
fn rectangles(s: &mut System, rng: &mut Rng, n: usize) -> (Vec<ConstraintId>, Vec<PointId>) {
    let mut dims = Vec::new();
    let mut pts = Vec::new();
    let mut prev: Option<Rect> = None;
    for i in 0..n {
        let r = rect(s, i as f64 * 30.0, 0.0, 20.0, 10.0);
        dims.push(
            s.add_constraint(HorizontalDistance {
                a: r.p[0],
                b: r.p[1],
                value: 20.0,
                signed: false,
            })
            .unwrap(),
        );
        dims.push(
            s.add_constraint(VerticalDistance {
                a: r.p[1],
                b: r.p[2],
                value: 10.0,
                signed: false,
            })
            .unwrap(),
        );
        match &prev {
            None => {
                s.add_constraint(FixPoint(r.p[0])).unwrap();
            }
            Some(p) => {
                dims.push(
                    s.add_constraint(HorizontalDistance {
                        a: p.p[1],
                        b: r.p[0],
                        value: 10.0,
                        signed: false,
                    })
                    .unwrap(),
                );
                dims.push(
                    s.add_constraint(VerticalDistance {
                        a: p.p[0],
                        b: r.p[0],
                        value: 0.0,
                        signed: false,
                    })
                    .unwrap(),
                );
            }
        }
        pts.extend_from_slice(&r.p);
        prev = Some(r);
    }
    for &p in &pts {
        let v = pt(s, p);
        s.set_point(p, [v[0] + rng.sym(1.0), v[1] + rng.sym(1.0)])
            .unwrap();
    }
    (dims, pts)
}

fn report(name: &str, s: &mut System, dims: &[ConstraintId]) {
    report_dof(name, s, dims, 0);
}

fn report_dof(name: &str, s: &mut System, dims: &[ConstraintId], dof: usize) {
    let n_constraints = s.constraints().count();
    let n_entities = s.entities().count();
    let t = Instant::now();
    let r = s.solve(&opts());
    let first = t.elapsed();
    assert!(r.is_ok(), "{r:?}");
    let first_iterations = r.iterations;
    // Incremental: change one dimension at a time and solve again.
    let rounds = 20;
    let t = Instant::now();
    let mut iterations = 0;
    for k in 0..rounds {
        let id = dims[(k * 7) % dims.len()];
        let v = s.dimension_value(id).unwrap();
        s.set_dimension_value(id, v + 1.0).unwrap();
        let r = s.solve(&opts());
        assert!(r.is_ok(), "{r:?}");
        iterations += r.iterations;
    }
    let incremental = t.elapsed() / rounds as u32;
    let t = Instant::now();
    let r = s.solve(&opts());
    let unchanged = t.elapsed();
    assert!(r.is_ok());
    let t = Instant::now();
    let an = s.analyze();
    let analysis = t.elapsed();
    eprintln!(
        "{name}: {n_entities} entities, {n_constraints} constraints; \
         first solve {first:?} ({first_iterations} iterations), \
         re-solve after a dimension change {incremental:?} ({:.1} iterations), \
         re-solve unchanged {unchanged:?}, analysis {analysis:?} (dof {})",
        iterations as f64 / rounds as f64,
        an.dof
    );
    assert_eq!(an.dof, dof);
    assert!(an.conflicts.is_empty());
}

#[test]
#[ignore]
fn bench_rectangles_2000_lines() {
    let mut s = System::new();
    let mut rng = Rng(97);
    let (dims, _) = rectangles(&mut s, &mut rng, 500);
    report("500 rectangles", &mut s, &dims);
}
