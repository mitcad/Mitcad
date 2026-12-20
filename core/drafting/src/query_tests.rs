// SPDX-License-Identifier: MIT
//! The store's queries against a scan of every entity (mitcad#4732): pick,
//! pick all, window, crossing and the view with its level-of-detail cut,
//! on random drawings, after removals and edits (the case where `rstar`
//! was seen to fail) and on a million entities.

use mitcad_geom2d::geometry::{Curve2, P2};

use crate::handle::Handle;
use crate::query::{Spatial, crosses, shown};
use crate::rect::Rect;
use crate::store::{Store, StoreItem};
use crate::test_shapes::{Geometry, Rng, Shape, circle, line, random_shape, random_shapes, xline};

/// The pick a scan finds: the nearest within the tolerance, of equals the
/// last in draw order.
fn scan_pick(s: &Store<Shape>, p: P2, tolerance: f64) -> Option<(Handle, f64)> {
    let mut best: Option<(Handle, f64)> = None;
    for e in s.iter() {
        let d = e.distance(p);
        if d <= tolerance && best.is_none_or(|(_, b)| d <= b) {
            best = Some((e.handle, d));
        }
    }
    best
}

fn scan_pick_all(s: &Store<Shape>, p: P2, tolerance: f64) -> Vec<Handle> {
    let mut found: Vec<(f64, usize, Handle)> = s
        .iter()
        .enumerate()
        .filter_map(|(i, e)| {
            let d = e.distance(p);
            (d <= tolerance).then_some((d, i, e.handle))
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
    found.into_iter().map(|(_, _, h)| h).collect()
}

fn scan_window(s: &Store<Shape>, r: &Rect) -> Vec<Handle> {
    s.iter().filter(|e| e.inside(r)).map(|e| e.handle).collect()
}

fn scan_crossing(s: &Store<Shape>, r: &Rect) -> Vec<Handle> {
    s.iter()
        .filter(|e| crosses(&***e, e.extent(), r))
        .map(|e| e.handle)
        .collect()
}

fn scan_view(s: &Store<Shape>, r: &Rect, min_size: f64) -> (Vec<Handle>, usize) {
    let mut shown_ones = Vec::new();
    let mut culled = 0;
    for e in s.iter() {
        match shown(&**e, e.extent(), r, min_size) {
            Some(true) => shown_ones.push(e.handle),
            Some(false) => {}
            None => culled += 1,
        }
    }
    (shown_ones, culled)
}

/// `count` random windows and picks in a square of side `size`, each
/// query's result checked against the scan. Returns how many queries found
/// something, so that a test can tell it tested anything.
fn check_against_scan(s: &Store<Shape>, rng: &mut Rng, size: f64, count: usize) -> usize {
    let mut found = 0;
    for k in 0..count {
        let half = [0.2, 2.0, 20.0, size / 4.0][k % 4];
        let c = [
            rng.range(-size * 0.05, size * 1.05),
            rng.range(-size * 0.05, size * 1.05),
        ];
        let r = Rect::around(c, half);
        let window = s.window(&r);
        assert_eq!(window, scan_window(s, &r), "window {r:?}");
        let crossing = s.crossing(&r);
        assert_eq!(crossing, scan_crossing(s, &r), "crossing {r:?}");
        let min_size = [0.0, size / 500.0][k % 2];
        let view = s.view(&r, min_size);
        let (handles, culled) = scan_view(s, &r, min_size);
        assert_eq!(
            (view.handles(), view.culled),
            (handles, culled),
            "view {r:?} {min_size}"
        );
        let tolerance = [0.05, 0.5, 3.0][k % 3];
        let picked = s.pick(c, tolerance);
        assert_eq!(
            picked.map(|p| (p.handle, p.distance)),
            scan_pick(s, c, tolerance),
            "pick {c:?} {tolerance}"
        );
        if let Some(p) = picked {
            assert_eq!(s.position(p.handle), Some(p.at));
        }
        assert_eq!(
            s.pick_all(c, tolerance)
                .iter()
                .map(|p| p.handle)
                .collect::<Vec<_>>(),
            scan_pick_all(s, c, tolerance),
            "pick all {c:?} {tolerance}"
        );
        found += usize::from(picked.is_some()) + usize::from(!crossing.is_empty());
    }
    found
}

#[test]
fn queries_answer_like_a_scan_on_random_drawings() {
    for seed in [3u64, 11, 97] {
        let s = Store::from_items(random_shapes(seed, 20_000, 1000.0, true)).unwrap();
        let mut rng = Rng::new(seed + 1);
        let found = check_against_scan(&s, &mut rng, 1000.0, 300);
        assert!(found > 100, "the queries should find something ({found})");
    }
}

#[test]
fn removals_and_edits_keep_every_chunk_index_right() {
    let size = 500.0;
    let mut s = Store::from_items(random_shapes(5, 10_000, size, true)).unwrap();
    let mut rng = Rng::new(17);
    let mut next = 20_000u64;
    for round in 0..12 {
        let handles = s.handles();
        let pick = |rng: &mut Rng| handles[(rng.f() * handles.len() as f64) as usize];
        // Removals one by one and many at once.
        for _ in 0..150 {
            let h = pick(&mut rng);
            s.remove(h);
        }
        let many: Vec<Handle> = (0..400).map(|_| pick(&mut rng)).collect();
        s.remove_many(&many);
        // Moves: replaced, and edited in place through the closure.
        for _ in 0..200 {
            let h = pick(&mut rng);
            if s.contains(h) {
                let moved = random_shape(&mut rng, h.0, size, false);
                assert!(s.replace(moved));
            }
        }
        let edited: Vec<Handle> = (0..300).map(|_| pick(&mut rng)).collect();
        let shift = [rng.range(-5.0, 5.0), rng.range(-5.0, 5.0)];
        s.modify_many(&edited, |e| {
            if let Geometry::Curve(Curve2::Line { a, b }) = &mut e.geometry {
                for p in [a, b] {
                    p[0] += shift[0];
                    p[1] += shift[1];
                }
            }
        });
        // New ones on top, at the bottom and between.
        for _ in 0..300 {
            next += 1;
            let shape = random_shape(&mut rng, next, size, true);
            if rng.f() < 0.8 {
                s.push(shape);
            } else {
                s.push_front(shape);
            }
        }
        for _ in 0..50 {
            let (h, anchor) = (pick(&mut rng), pick(&mut rng));
            s.move_next_to(h, anchor, rng.f() < 0.5);
        }
        assert_eq!(s.iter().count(), s.len(), "round {round}");
        let found = check_against_scan(&s, &mut rng, size, 60);
        assert!(
            found > 10,
            "round {round}: the queries should find something ({found})"
        );
    }
}

#[test]
fn a_million_entities_answer_like_a_scan() {
    let size = 100_000.0;
    let s = Store::from_items(random_shapes(23, 1_000_000, size, true)).unwrap();
    let mut rng = Rng::new(29);
    let found = check_against_scan(&s, &mut rng, size, 12);
    assert!(found > 0, "the queries should find something");
}

#[test]
fn of_equally_near_entities_the_topmost_is_picked_first() {
    let mut s = Store::from_items([
        line(1, [0.0, 0.0], [10.0, 0.0]),
        line(2, [0.0, 0.0], [10.0, 0.0]),
        circle(3, [5.0, 2.2], 1.0),
    ])
    .unwrap();
    let p = s.pick([5.0, 0.5], 1.0).unwrap();
    assert_eq!((p.handle, p.distance), (Handle(2), 0.5));
    let all: Vec<Handle> = s
        .pick_all([5.0, 0.5], 1.0)
        .iter()
        .map(|p| p.handle)
        .collect();
    assert_eq!(all, [Handle(2), Handle(1), Handle(3)]);
    assert!(s.send_to_back(Handle(2)));
    assert_eq!(s.pick([5.0, 0.5], 1.0).map(|p| p.handle), Some(Handle(1)));
    assert_eq!(s.pick([5.0, 5.0], 1.0), None);
}

#[test]
fn construction_lines_are_found_everywhere_but_never_inside_a_window() {
    let s = Store::from_items([
        xline(1, [0.0, 0.0], [1.0, 1.0]),
        line(2, [50.0, 0.0], [51.0, 0.0]),
    ])
    .unwrap();
    let far = Rect::around([1000.0, 1000.0], 1.0);
    assert_eq!(s.crossing(&far), [Handle(1)]);
    assert!(
        s.window(&Rect::around([0.0, 0.0], 1e9))
            .contains(&Handle(2))
    );
    assert!(
        !s.window(&Rect::around([0.0, 0.0], 1e9))
            .contains(&Handle(1))
    );
    assert_eq!(
        s.pick([1000.0, 1001.0], 1.0).map(|p| p.handle),
        Some(Handle(1))
    );
    assert!(s.crossing(&Rect::around([1000.0, 0.0], 1.0)).is_empty());
    assert_eq!(s.view(&far, 0.0).handles(), [Handle(1)]);
}

#[test]
fn a_view_leaves_out_what_is_smaller_than_its_level_of_detail() {
    let mut shapes: Vec<Shape> = (1..=100)
        .map(|h| circle(h, [h as f64, 0.0], 0.01))
        .collect();
    shapes.push(line(101, [0.0, 0.0], [100.0, 0.0]));
    let s = Store::from_items(shapes).unwrap();
    let r = Rect::new([-1.0, -1.0], [101.0, 1.0]);
    let all = s.view(&r, 0.0);
    assert_eq!((all.len(), all.culled), (101, 0));
    let coarse = s.view(&r, 0.5);
    assert_eq!(coarse.handles(), [Handle(101)]);
    assert_eq!(coarse.culled, 100);
    assert_eq!(coarse.chunks.len(), 1);
    assert_eq!(coarse.chunks[0].token, s.chunk_tokens()[0]);
}
