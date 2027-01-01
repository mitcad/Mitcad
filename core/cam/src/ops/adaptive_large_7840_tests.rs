// SPDX-License-Identifier: MIT
//! Adaptive clearing of areas over the finest cells its load is measured in
//! (mitcad#7840, GitHub #2078): a ring of stock round a square box, as
//! reported. Each side of the ring is cut on its own, not a piece here and
//! a piece across it, whether the ring is measured in larger cells or, too
//! large for those, not at all; what was not measured is told. The paths are
//! checked on a stock of the tests' own.

use std::collections::VecDeque;

use super::adaptive::{Adaptive, engagement_of_depth, too_large_to_measure};
use super::entry::Entry;
use super::pocket::{PocketOp, pocket};
use super::roughing::{Roughing3dOp, Told, roughing_told};
use super::surface::Surface;
use super::{Depths, Direction, Heights};
use crate::collision::TriMesh;
use crate::geom::{Contour, Region};
use crate::tool::{Cutting, Tool};
use crate::toolpath::{Move, P3, Toolpath, move_points};

/// The reported Optimal Load and Stock to Leave (mm).
const LOAD: f64 = 1.9;
const LEAVE: f64 = 0.3;
/// The floor cut.
const FLOOR: f64 = -2.0;

/// A box `part` wide and long in the middle of a stock `side` larger all
/// round, for a tool `d` wide; with a `part` of 0 no box but a plain pocket,
/// `side` from its middle to each wall.
#[derive(Clone, Copy, Debug)]
struct Ring {
    d: f64,
    part: f64,
    side: f64,
}

impl Ring {
    fn tool(&self) -> Tool {
        Tool::flat_end_mill(1, self.d)
    }

    fn outline(&self, by: f64) -> Contour {
        Contour::rectangle([-by, -by], [self.part + by, self.part + by])
    }

    fn adaptive(&self, both_ways: bool) -> Adaptive {
        Adaptive {
            max_engagement: engagement_of_depth(LOAD, self.d / 2.0),
            both_ways,
            ..Adaptive::default()
        }
    }

    fn roughing(&self, both_ways: bool) -> Roughing3dOp {
        Roughing3dOp {
            boundary: Some(Region::new(self.outline(self.side), Vec::new())),
            stepover: None,
            direction: Direction::Climb,
            depths: DEPTHS,
            heights: HEIGHTS,
            stock_to_leave: LEAVE,
            floor_stock: Some(0.0),
            cutting: CUTTING,
            entry: HELIX,
            adaptive: Some(self.adaptive(both_ways)),
            tolerance: None,
            stock_contours: None,
            stock_offset: None,
            fine_step_down: None,
            deep_first: false,
            wide_where_shallow: false,
        }
    }

    /// The ring roughed in 3D; a plain pocket as a hollow in a block with
    /// walls 10 mm thick.
    fn roughed(&self, both_ways: bool) -> (Toolpath, Told) {
        let mut mesh = TriMesh::default();
        let mut op = self.roughing(both_ways);
        if self.part > 0.0 {
            cuboid(&mut mesh, [0.0, 0.0, -10.0], [self.part, self.part, 0.0]);
        } else {
            let (a, b) = (self.side, self.side + 10.0);
            cuboid(&mut mesh, [-b, -b, -10.0], [b, b, FLOOR]);
            for (lo, hi) in [
                ([-b, -b], [b, -a]),
                ([-b, a], [b, b]),
                ([-b, -a], [-a, a]),
                ([a, -a], [b, a]),
            ] {
                cuboid(&mut mesh, [lo[0], lo[1], FLOOR], [hi[0], hi[1], 0.0]);
            }
            op.boundary = Some(Region::new(self.outline(b), Vec::new()));
        }
        let surface = Surface::new(&mesh).unwrap();
        roughing_told(&op, &surface, &self.tool()).unwrap()
    }

    /// How far a place is from the box, or in a plain pocket from the
    /// nearest wall.
    fn off(&self, p: [f64; 2]) -> f64 {
        if self.part > 0.0 {
            let out = p.map(|v| (-v).max(v - self.part).max(0.0));
            out[0].hypot(out[1])
        } else {
            self.side - p[0].abs().max(p[1].abs())
        }
    }

    /// The ring as a pocket with the box, if there is one, as its island.
    fn pocket(&self) -> PocketOp {
        PocketOp {
            region: Region::new(
                self.outline(self.side),
                match self.part > 0.0 {
                    true => vec![self.outline(0.0)],
                    false => Vec::new(),
                },
            ),
            stepover: None,
            direction: Direction::Climb,
            depths: DEPTHS,
            heights: HEIGHTS,
            stock_to_leave: LEAVE,
            cutting: CUTTING,
            entry: HELIX,
            adaptive: Some(self.adaptive(false)),
            finish: Default::default(),
        }
    }
}

const DEPTHS: Depths = Depths {
    top: 0.0,
    bottom: FLOOR,
    step_down: 3.0,
};
const HEIGHTS: Heights = Heights {
    clearance: 4.0,
    retract: 2.0,
    feed: None,
};
const CUTTING: Cutting = Cutting {
    spindle_rpm: 10_000.0,
    feed: 1200.0,
    plunge_feed: 300.0,
    ramp_feed: None,
};
const HELIX: Entry = Entry::Helix {
    radius: 0.8,
    angle: 5.0,
};

/// A closed box between two corners, its triangles facing out.
fn cuboid(mesh: &mut TriMesh, lo: P3, hi: P3) {
    let base = mesh.vertices.len() as u32;
    for i in 0..8 {
        mesh.vertices
            .push([0, 1, 2].map(|k| if (i >> k) & 1 == 1 { hi[k] } else { lo[k] }));
    }
    for q in [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ] {
        mesh.triangles.push([base + q[0], base + q[1], base + q[2]]);
        mesh.triangles.push([base + q[0], base + q[2], base + q[3]]);
    }
}

fn apart(a: P3, b: P3) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The rapids more than 50 mm long, as the report counts them.
fn long_rapids(path: &Toolpath) -> usize {
    path.moves
        .windows(2)
        .filter(|w| matches!(w[1], Move::Rapid { .. }) && apart(w[0].to(), w[1].to()) > 50.0)
        .count()
}

/// What a path does to a ring's stock.
#[derive(Debug)]
struct Cut {
    /// The share of the length cut in which a stretch as long as the tool's
    /// radius takes more than a tenth over the load.
    over: f64,
    /// What stands in the end farther than `near` from the stock's edge and
    /// out of the stock to leave (mm²).
    stands: f64,
}

/// Runs `path` through the ring's stock, on squares of a twentieth of a
/// millimetre: no way across through the air is lower than the retract
/// height, and the tool keeps the stock to leave off the box or the walls.
fn cut(path: &Toolpath, ring: &Ring, near: f64) -> Cut {
    const G: f64 = 0.05;
    let r = ring.d / 2.0;
    let (lo, wide) = (-ring.side, ring.part + 2.0 * ring.side);
    let n = (wide / G).round() as usize;
    let at = |i: usize| lo + (i as f64 + 0.5) * G;
    let off = |p: [f64; 2]| ring.off(p);
    let mut stock: Vec<bool> = (0..n * n)
        .map(|k| off([at(k % n), at(k / n)]) > 0.0)
        .collect();
    let mut last: VecDeque<(f64, f64)> = VecDeque::new();
    let (mut length, mut over) = (0.0, 0.0);
    for pair in path.moves.windows(2) {
        let (from, m) = (pair[0].to(), &pair[1]);
        let to = m.to();
        if matches!(m, Move::Rapid { .. }) {
            assert!(
                apart(from, to) < 1e-6 || from[2].min(to[2]) > HEIGHTS.retract - 1e-9,
                "across through the stock: {from:?} to {to:?}"
            );
            last.clear();
            continue;
        }
        let floor = (from[2] - FLOOR).abs() < 1e-6 && (to[2] - FLOOR).abs() < 1e-6;
        let mut p = from;
        for q in move_points(from, m, 1e-3) {
            let long = apart(p, q);
            let steps = ((long / (r / 8.0)).ceil() as usize).max(1);
            for k in 1..=steps {
                let t = k as f64 / steps as f64;
                let c = [0, 1, 2].map(|i| p[i] + (q[i] - p[i]) * t);
                if c[2] > -1e-9 {
                    continue;
                }
                assert!(
                    off([c[0], c[1]]) > r + LEAVE - 0.02,
                    "into the stock to leave at {c:?}"
                );
                if c[2] > FLOOR + 1e-6 {
                    // (On its way down: the floor is cut at its end.)
                    continue;
                }
                let cell = |v: f64| ((v - lo) / G).floor().clamp(0.0, n as f64) as usize;
                let mut took = 0.0;
                for j in cell(c[1] - r)..(cell(c[1] + r) + 1).min(n) {
                    for i in cell(c[0] - r)..(cell(c[0] + r) + 1).min(n) {
                        let d = [at(i) - c[0], at(j) - c[1]];
                        if stock[j * n + i] && d[0].hypot(d[1]) <= r {
                            stock[j * n + i] = false;
                            took += G * G;
                        }
                    }
                }
                if !floor {
                    continue;
                }
                let step = long / steps as f64;
                last.push_back((step, took));
                let mut stretch: f64 = last.iter().map(|s| s.0).sum();
                while last.len() > 1 && stretch - last[0].0 >= r {
                    stretch -= last[0].0;
                    last.pop_front();
                }
                if took > 0.0 {
                    length += step;
                }
                let taken: f64 = last.iter().map(|s| s.1).sum();
                if took > 0.0 && stretch >= r * (1.0 - 1e-9) && taken / stretch > 1.1 * LOAD {
                    over += step;
                }
            }
            p = q;
        }
    }
    let stands = (0..n * n)
        .filter(|&k| {
            let p = [at(k % n), at(k / n)];
            let inside = p.iter().all(|v| v - lo > near && lo + wide - v > near);
            stock[k] && inside && off(p) > LEAVE + 0.1
        })
        .count() as f64;
    assert!(length > 0.0);
    Cut {
        over: over / length,
        stands: stands * G * G,
    }
}

/// `make` of each of `items` beside each other.
fn each<T: Sync, R: Send>(items: &[T], make: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let make = &make;
    std::thread::scope(|scope| {
        let made: Vec<_> = items.iter().map(|t| scope.spawn(move || make(t))).collect();
        made.into_iter().map(|t| t.join().unwrap()).collect()
    })
}

/// The reported sizes on both sides of the finest cells' limit, 77 and
/// 78 mm: the larger one went from side to side at each cut (58 rapids over
/// 50 mm, twice the time), and Both Ways changed nothing. Both are now cut
/// alike, and Both Ways saves the ways back there too.
#[test]
fn a_ring_just_over_the_finest_cells_is_cut_like_one_just_under() {
    let ring = |part| Ring {
        d: 3.175,
        part,
        side: 8.0,
    };
    let jobs = [(ring(77.0), false), (ring(78.0), false), (ring(78.0), true)];
    let made = each(&jobs, |(ring, both_ways)| ring.roughed(*both_ways));
    for ((ring, both_ways), (path, told)) in jobs.iter().zip(&made) {
        let long = long_rapids(path);
        assert!(long <= 4, "{ring:?} {both_ways}: {long} long rapids");
        assert!(!told.unmeasured, "{ring:?} {both_ways}");
        let cut = cut(path, ring, 0.0);
        assert!(cut.over < 0.02, "{ring:?} {both_ways}: {} over", cut.over);
        assert!(cut.stands < 0.5, "{ring:?} {both_ways}: {}", cut.stands);
    }
    let time = |k: usize| made[k].0.duration(1200.0);
    assert!(
        time(1) < 1.25 * time(0),
        "{} min for 78 mm, {} for 77",
        time(1),
        time(0)
    );
    assert!(
        time(2) < 0.95 * time(1),
        "{} min both ways, {} one way",
        time(2),
        time(1)
    );
}

/// The reported rings well over the limit, for both cutters and as a 2D
/// Adaptive Clearing: 248, 422 and 240 rapids, most of them across the box.
#[test]
fn large_rings_are_cut_one_side_after_the_other() {
    let small = Ring {
        d: 3.175,
        part: 100.0,
        side: 10.0,
    };
    let wide = Ring {
        d: 6.0,
        part: 170.0,
        side: 10.0,
    };
    let jobs = [(small, false), (wide, false), (small, true)];
    let made = each(&jobs, |(ring, flat)| match flat {
        false => ring.roughed(false),
        true => {
            let op = ring.pocket();
            assert!(!too_large_to_measure(&op, &ring.tool()));
            (pocket(&op, &ring.tool()).unwrap(), Told::default())
        }
    });
    for ((ring, flat), (path, told)) in jobs.iter().zip(&made) {
        let long = long_rapids(path);
        assert!(long <= 4, "{ring:?} {flat}: {long} long rapids");
        assert!(!told.unmeasured, "{ring:?}");
        // (A pocket keeps off its outer walls, and rounds their corners.)
        let cut = cut(path, ring, if *flat { 1.5 } else { 0.0 });
        assert!(cut.over < 0.02, "{ring:?} {flat}: {} over", cut.over);
        assert!(cut.stands < 0.5, "{ring:?} {flat}: {}", cut.stands);
    }
}

/// A plain pocket 120 mm wide, over the finest cells' limit, in 2D and as a
/// level of 3D Roughing: planned by the rings, no slower than before its load
/// was measured (11.2 min; walked in the larger cells it took 34.8), and
/// within the load (mitcad#8018).
#[test]
fn a_large_plain_pocket_is_cut_by_the_rings_and_no_slower_than_unmeasured() {
    let ring = Ring {
        d: 3.175,
        part: 0.0,
        side: 60.0,
    };
    let made = each(&[true, false], |&flat| match flat {
        true => {
            let op = ring.pocket();
            assert!(!too_large_to_measure(&op, &ring.tool()));
            (pocket(&op, &ring.tool()).unwrap(), Told::default())
        }
        false => ring.roughed(false),
    });
    let found: Vec<(f64, usize, Cut)> = made
        .iter()
        .map(|(path, _)| {
            (
                path.duration(1200.0),
                long_rapids(path),
                cut(path, &ring, 1.5),
            )
        })
        .collect();
    assert!(!made[1].1.unmeasured);
    // (Both told of, with either wrong.)
    assert!(
        found
            .iter()
            .all(|(time, _, cut)| *time <= 11.2 && cut.over < 0.02 && cut.stands < 0.5),
        "minutes, long rapids and cuts in 2D and 3D: {found:?}"
    );
}

/// A ring too large for any cells fine enough for its tool: told, and cut
/// one side after the other all the same, all of it, each time alike; Both
/// Ways saves the ways back.
#[test]
fn a_ring_too_large_to_measure_is_told_and_cut_one_side_after_the_other() {
    let ring = Ring {
        d: 3.175,
        part: 184.0,
        side: 8.0,
    };
    let made = each(&[false, true, false], |&both_ways| ring.roughed(both_ways));
    assert!(made[0] == made[2], "made otherwise the second time");
    for (path, told) in &made[..2] {
        assert!(told.unmeasured);
        let long = long_rapids(path);
        assert!(long <= 4, "{long} long rapids");
        let cut = cut(path, &ring, 0.0);
        assert!(cut.stands < 0.5, "{} mm2 left", cut.stands);
    }
    let [one_way, both_ways] = [0, 1].map(|k| made[k].0.duration(1200.0));
    assert!(
        both_ways < 0.95 * one_way,
        "{both_ways} min both ways, {one_way} one way"
    );
}

/// One level too large to be measured, the skin over a block, and one that
/// is measured, a hollow in it: told. The same on a small block is not.
#[test]
fn a_level_too_large_to_measure_is_told_of_among_others() {
    let told = each(&[200.0, 40.0], |&wide| {
        let ring = Ring {
            d: 3.175,
            part: wide,
            side: 0.0,
        };
        // A block with a hollow 14 mm wide in its middle, 2 mm deep, and
        // 1 mm of stock on top.
        let (a, b) = (0.5 * wide - 7.0, 0.5 * wide + 7.0);
        let mut mesh = TriMesh::default();
        cuboid(&mut mesh, [0.0, 0.0, -10.0], [wide, wide, -3.0]);
        for (lo, hi) in [
            ([0.0, 0.0], [wide, a]),
            ([0.0, b], [wide, wide]),
            ([0.0, a], [a, b]),
            ([b, a], [wide, b]),
        ] {
            cuboid(&mut mesh, [lo[0], lo[1], -3.0], [hi[0], hi[1], -1.0]);
        }
        let mut op = ring.roughing(false);
        op.depths.bottom = -3.0;
        let (path, told) = roughing_told(&op, &Surface::new(&mesh).unwrap(), &ring.tool()).unwrap();
        for z in [-1.0, -3.0] {
            let cuts = |w: &[Move]| w.iter().all(|m| (m.to()[2] - z).abs() < 1e-6);
            assert!(path.moves.windows(2).any(cuts), "{wide} mm: nothing at {z}");
        }
        told
    });
    assert!(told[0].unmeasured);
    assert!(!told[1].unmeasured);
}
