// SPDX-License-Identifier: MIT
//! Tests of the crests of modelled threads (mitcad#6749) on a shaft made
//! here. A real thread's are `cli.print_exclude_copies`
//! (`tools/cli/print-exclude-copies-test.py`).

use super::*;
use crate::mesh_tools::check::openings;
use crate::mesh_tools::relief::{ReliefFace, ReliefSurface, relief};
use crate::mesh_tools::volume;

const RADIUS: f64 = 5.0;
/// Round the shaft; a thread's edge rises a row at each.
const SIDES: u32 = 24;
/// A row's height (mm): a lead of 1.5 mm.
const ROW: f64 = 1.5 / SIDES as f64;
/// The shaft's height: 6 mm.
const ROWS: u32 = 96;
/// The part of a turn that is groove; the rest is the crest.
const GROOVE: u32 = 21;

const WALL: u32 = 0;
/// The flanks of the first thread and of the second: a face is one piece, so
/// no two threads have one in common.
const FLANKS: [[u32; 2]; 2] = [[3, 4], [6, 7]];
const FLAT_END: u32 = 5;
const FACES: u32 = 8;

/// A shaft on Z, its wall (face 0) in rows of triangles whose slanting edges
/// are helices: `face` gives each its face by its row and by where it is
/// across the thread, 0 to `SIDES`. The bottom is face 1, the top face 2.
fn shaft(face: impl Fn(u32, u32, u32) -> u32) -> (TriangleMesh, Vec<u32>) {
    let mut vertices = vec![[0.0; 3], [0.0, 0.0, f64::from(ROWS) * ROW]];
    for row in 0..=ROWS {
        for k in 0..SIDES {
            let a = TAU * f64::from(k) / f64::from(SIDES);
            vertices.push([RADIUS * a.cos(), RADIUS * a.sin(), f64::from(row) * ROW]);
        }
    }
    let at = |row: u32, k: u32| 2 + row * SIDES + k % SIDES;
    let (mut triangles, mut of) = (Vec::new(), Vec::new());
    for k in 0..SIDES {
        for row in 0..ROWS {
            triangles.push([at(row, k), at(row, k + 1), at(row + 1, k + 1)]);
            of.push(face(row, k, (row + 2 * SIDES - k - 1) % SIDES));
            triangles.push([at(row, k), at(row + 1, k + 1), at(row + 1, k)]);
            of.push(face(row, k, (row + SIDES - k) % SIDES));
        }
        triangles.push([0, at(0, k + 1), at(0, k)]);
        triangles.push([1, at(ROWS, k), at(ROWS, k + 1)]);
        of.extend([1, 2]);
    }
    let mesh = TriangleMesh {
        vertices,
        triangles,
    };
    (mesh, of)
}

/// The shaft with one or two threads in these rows, each of two flanks of its
/// own, with a flat end where it ends on the shaft.
fn threaded(threads: &[(u32, u32)]) -> (TriangleMesh, Vec<u32>) {
    shaft(|row, _, across| {
        if across >= GROOVE {
            return WALL;
        }
        let on = |(from, to): &(u32, u32)| (*from..*to).contains(&row);
        if let Some(thread) = threads.iter().position(on) {
            return FLANKS[thread][usize::from(2 * across > GROOVE)];
        }
        let beside = |(from, to): &(u32, u32)| row + 1 == *from || row == *to;
        if threads.iter().any(beside) {
            FLAT_END
        } else {
            WALL
        }
    })
}

fn wall() -> Vec<Option<RoundFace>> {
    let mut round = vec![None; FACES as usize];
    round[WALL as usize] = Some(RoundFace {
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radius: RADIUS,
    });
    round
}

fn found((mesh, of): &(TriangleMesh, Vec<u32>)) -> ThreadCrests {
    let grooves: Vec<bool> = (0..FACES)
        .map(|f| FLANKS.as_flattened().contains(&f))
        .collect();
    thread_crests(mesh, of, &wall(), &grooves)
}

/// The threads found are these, by their rows.
fn threads_are(found: &ThreadCrests, rows: &[(u32, u32)]) {
    assert!(found.whole.is_empty(), "{found:?}");
    let threads = &found.parts[&WALL];
    assert_eq!(threads.len(), rows.len(), "{found:?}");
    for ((low, high), (from, to)) in threads.iter().zip(rows) {
        assert!((low - f64::from(*from) * ROW).abs() < 1e-9, "{found:?}");
        assert!((high - f64::from(*to) * ROW).abs() < 1e-9, "{found:?}");
    }
}

#[test]
fn a_thread_along_the_whole_face_leaves_only_crests() {
    let crests = found(&threaded(&[(0, ROWS)]));
    assert_eq!(crests.whole, BTreeSet::from([WALL]));
    assert!(crests.parts.is_empty(), "{crests:?}");
}

#[test]
fn a_thread_along_part_of_the_face_ends_where_its_grooves_do() {
    let half = ROWS / 2;
    threads_are(&found(&threaded(&[(0, half)])), &[(0, half)]);
    // In the middle, and one at either end.
    threads_are(&found(&threaded(&[(30, 60)])), &[(30, 60)]);
    let both = [(0, 30), (66, ROWS)];
    threads_are(&found(&threaded(&both)), &both);
    // A left-hand one: the shaft mirrored.
    let (mut mesh, of) = threaded(&[(0, half)]);
    for p in &mut mesh.vertices {
        p[0] = -p[0];
    }
    for t in &mut mesh.triangles {
        t.swap(1, 2);
    }
    threads_are(&found(&(mesh, of)), &[(0, half)]);
}

#[test]
fn other_edges_of_a_threads_faces_are_no_crests() {
    // Along circles, along the axis, and a threaded hole's rim in the side.
    let ring = shaft(|row, _, _| if (30..60).contains(&row) { 3 } else { WALL });
    let strip = shaft(|_, k, _| if (3..9).contains(&k) { 3 } else { WALL });
    let hole = shaft(|row, k, _| {
        let z = (f64::from(row) - 48.0) * ROW;
        let round = (f64::from(k) - 12.0) * TAU * RADIUS / f64::from(SIDES);
        if z.hypot(round) < 2.5 { 3 } else { WALL }
    });
    for made in [ring, strip, hole] {
        assert!(made.1.contains(&3));
        assert_eq!(found(&made), ThreadCrests::default());
    }
}

/// A wall in two triangles a side, with these threads (mm) cut off it.
fn cut_plain(threads: &[Threaded]) -> CutCrests {
    let height = 10.0;
    let mut vertices = vec![[0.0; 3], [0.0, 0.0, height]];
    let mut triangles = Vec::new();
    let mut of = Vec::new();
    for k in 0..SIDES {
        let a = TAU * f64::from(k) / f64::from(SIDES);
        for z in [0.0, height] {
            vertices.push([RADIUS * a.cos(), RADIUS * a.sin(), z]);
        }
        let (low, next) = (2 + 2 * k, 2 + 2 * ((k + 1) % SIDES));
        triangles.extend([
            [low, next, next + 1],
            [low, next + 1, low + 1],
            [0, next, low],
            [1, low + 1, next + 1],
        ]);
        of.extend([WALL, WALL, 1, 2]);
    }
    let mesh = TriangleMesh {
        vertices,
        triangles,
    };
    let parts = BTreeMap::from([(WALL, threads.to_vec())]);
    let cut = cut_crests(&mesh, &of, &wall(), &parts, FACES);
    assert!(openings(&cut.mesh).closed());
    assert!((volume(&cut.mesh) - volume(&mesh)).abs() < 1e-9);
    assert_eq!(cut.of, [WALL]);
    cut
}

#[test]
fn the_crests_are_cut_from_the_plain_rest() {
    let sides = 2.0 * RADIUS * (PI / f64::from(SIDES)).sin() * f64::from(SIDES);
    for threads in [vec![(0.0, 4.0)], vec![(0.0, 2.0), (3.0, 5.5), (9.0, 10.0)]] {
        let cut = cut_plain(&threads);
        let mut crests = 0;
        for (t, face) in cut.faces.iter().enumerate() {
            if ![WALL, FACES].contains(face) {
                continue;
            }
            let along = super::super::corners(&cut.mesh, t).map(|p| p[2]);
            let inside = |(from, to): &Threaded| {
                along
                    .iter()
                    .all(|z| (*from - 1e-9..=*to + 1e-9).contains(z))
            };
            assert_eq!(threads.iter().any(inside), *face == FACES, "{along:?}");
            crests += usize::from(*face == FACES);
        }
        assert_eq!(crests, cut.triangles);
        let length: f64 = threads.iter().map(|(from, to)| to - from).sum();
        assert!((cut.area - sides * length).abs() < 1e-6, "{}", cut.area);
    }
}

#[test]
fn the_plain_rest_has_relief_and_the_crests_none() {
    let half = ROWS / 2;
    let made = threaded(&[(0, half)]);
    let crests = found(&made);
    let cut = cut_crests(&made.0, &made.1, &wall(), &crests.parts, FACES);
    let relieved = ReliefFace {
        surface: ReliefSurface::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius: RADIUS,
            hollow: false,
        },
        height: Box::new(|_| 0.2),
    };
    let faces = BTreeMap::from([(WALL, relieved)]);
    let (mesh, of) = relief(&cut.mesh, &cut.faces, &faces, 0.5, 0.2, &|| false).unwrap();
    assert!(openings(&mesh).closed());
    let end = f64::from(half) * ROW;
    let mut highest = 0.0f64;
    for (t, face) in of.iter().enumerate() {
        for [x, y, z] in super::super::corners(&mesh, t) {
            if *face == WALL {
                assert!(z > end - 1e-9, "{z}");
                highest = highest.max(x.hypot(y));
            } else {
                assert!(x.hypot(y) < RADIUS + 1e-9);
            }
        }
    }
    assert!(of.contains(&FACES));
    assert!((highest - RADIUS - 0.2).abs() < 1e-6, "{highest}");
}
