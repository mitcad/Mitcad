// SPDX-License-Identifier: MIT
//! Tests of the drafting store (mitcad#4732, the store adapted from
//! CADCraft): copy-on-write chunks, content tokens per chunk, equality by
//! pointers and tokens, draw order and chunks as saved.

use crate::handle::Handle;
use crate::rect::Rect;
use crate::store::{CHUNK_MAX, ChunkToken, Store, StoreItem};
use crate::test_shapes::{Shape, circle, line, random_shapes};

fn lines(n: u64) -> Vec<Shape> {
    (1..=n)
        .map(|h| line(h, [h as f64, 0.0], [h as f64, 1.0]))
        .collect()
}

fn order(s: &Store<Shape>) -> Vec<u64> {
    s.iter().map(|e| e.handle.0).collect()
}

fn chunk_sizes(s: &Store<Shape>) -> Vec<usize> {
    s.chunks().map(|c| c.len()).collect()
}

/// The places of the chunks whose tokens differ (the stores have as many
/// chunks).
fn changed(before: &[ChunkToken], after: &[ChunkToken]) -> Vec<usize> {
    assert_eq!(before.len(), after.len(), "as many chunks");
    before
        .iter()
        .zip(after)
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn one_edit_of_a_million_entities_copies_one_chunk() {
    let mut store = Store::from_items(random_shapes(1, 1_000_000, 100_000.0, false)).unwrap();
    assert_eq!(store.len(), 1_000_000);
    assert_eq!(store.chunk_count(), 1_000_000usize.div_ceil(CHUNK_MAX));
    let snapshot = store.clone();
    assert!(store.same_as(&snapshot));
    assert!(store == snapshot);
    let tokens = store.chunk_tokens();

    let h = Handle(500_000);
    assert!(store.modify(h, |s| s.layer = 7));
    let edited = changed(&tokens, &store.chunk_tokens());
    assert_eq!(
        edited,
        [store.position(h).unwrap().chunk as usize],
        "only its chunk"
    );
    let shared = store
        .chunks()
        .zip(snapshot.chunks())
        .filter(|(a, b)| a.same_chunk(b))
        .count();
    assert_eq!(
        shared,
        store.chunk_count() - 1,
        "every other chunk is shared"
    );
    assert_ne!(store.content_token(), snapshot.content_token());
    assert!(!store.same_as(&snapshot));
    assert!(store != snapshot);
    assert_eq!(
        snapshot.get(h).unwrap().layer,
        0,
        "the snapshot keeps the old entity"
    );
    assert_eq!(store.get(h).unwrap().layer, 7);

    // A move: the index of the edited chunk follows, the snapshot's not.
    let far = Handle(1234);
    assert!(store.replace(line(far.0, [300_000.0, 300_000.0], [300_001.0, 300_000.0])));
    let there = Rect::new([299_999.0, 299_999.0], [300_002.0, 300_001.0]);
    assert_eq!(store.crossing(&there), [far]);
    assert!(snapshot.crossing(&there).is_empty());
    assert!(store.bounds().unwrap().contains([300_001.0, 300_000.0]));
}

type Edit = Box<dyn Fn(&mut Store<Shape>)>;

fn edit(f: impl Fn(&mut Store<Shape>) + 'static) -> Edit {
    Box::new(f)
}

#[test]
fn every_edit_changes_the_tokens_of_the_chunks_it_touches_only() {
    // Three chunks: 1024, 1024 and 952 entities.
    let base = Store::from_items(lines(3000)).unwrap();
    assert_eq!(chunk_sizes(&base), [1024, 1024, 952]);
    let tokens = base.chunk_tokens();
    assert_eq!(base.clone().chunk_tokens(), tokens, "a clone shares them");
    let in_chunk = |c: usize| Handle((c * CHUNK_MAX + 5) as u64);

    let cases: Vec<(&str, Edit, Vec<usize>)> = vec![
        (
            "push",
            edit(|s| s.push(line(9001, [0.0, 0.0], [1.0, 1.0]))),
            vec![2],
        ),
        (
            "replace",
            edit(move |s| {
                assert!(s.replace(line(in_chunk(1).0, [5.0, 5.0], [6.0, 6.0])));
            }),
            vec![1],
        ),
        (
            "modify",
            edit(move |s| {
                assert!(s.modify(in_chunk(0), |e| e.layer = 3));
            }),
            vec![0],
        ),
        (
            "modify many",
            edit(move |s| {
                let handles = [in_chunk(0), in_chunk(2), Handle(99_999)];
                assert_eq!(s.modify_many(&handles, |e| e.layer = 4), 2);
            }),
            vec![0, 2],
        ),
        (
            "remove",
            edit(move |s| {
                assert!(s.remove(in_chunk(1)).is_some());
            }),
            vec![1],
        ),
        (
            "remove many",
            edit(move |s| {
                assert_eq!(s.remove_many(&[in_chunk(2), in_chunk(0)]).len(), 2);
            }),
            vec![0, 2],
        ),
        (
            "move next to",
            edit(move |s| {
                assert!(s.move_next_to(in_chunk(0), Handle(2), true));
            }),
            vec![0],
        ),
    ];
    for (name, edit, expected) in cases {
        let mut s = base.clone();
        edit(&mut s);
        assert_ne!(
            s.content_token(),
            base.content_token(),
            "{name}: the store's token"
        );
        assert_eq!(changed(&tokens, &s.chunk_tokens()), expected, "{name}");
    }

    // An edit at the bottom of a full first chunk starts a chunk of its
    // own there; the others keep their tokens.
    let mut s = base.clone();
    s.push_front(line(9002, [0.0, 0.0], [1.0, 1.0]));
    assert_eq!(chunk_sizes(&s), [1, 1024, 1024, 952]);
    assert_eq!(s.chunk_tokens()[1..], tokens[..]);
    // Sorting makes every chunk new.
    let mut s = base.clone();
    s.sort_by_key(|e| std::cmp::Reverse(e.handle.0));
    assert!(s.chunk_tokens().iter().all(|t| !tokens.contains(t)));
    assert_eq!(s.iter().next().map(|e| e.handle), Some(Handle(3000)));
}

#[test]
fn snapshots_are_independent() {
    let mut s = Store::from_items(lines(10)).unwrap();
    let snapshot = s.clone();
    s.remove(Handle(3));
    s.modify(Handle(4), |e| e.layer = 9);
    s.push(circle(11, [0.0, 0.0], 1.0));
    assert!(snapshot.get(Handle(3)).is_some());
    assert_eq!(snapshot.get(Handle(4)).map(|e| e.layer), Some(0));
    assert!(snapshot.get(Handle(11)).is_none());
    assert_eq!(snapshot.len(), 10);
    assert_eq!(s.get(Handle(4)).map(|e| e.layer), Some(9));
    assert_eq!(s.len(), 10);
    assert!(s.get(Handle(3)).is_none());
}

#[test]
fn draw_order_moves_and_neighbours() {
    let mut s = Store::from_items(lines(5)).unwrap();
    assert!(s.bring_to_front(Handle(1)));
    assert_eq!(s.last().map(|e| e.handle), Some(Handle(1)));
    assert!(s.send_to_back(Handle(5)));
    assert_eq!(order(&s), [5, 2, 3, 4, 1]);
    assert!(s.move_next_to(Handle(1), Handle(2), false));
    assert_eq!(order(&s), [5, 1, 2, 3, 4]);
    assert!(s.move_next_to(Handle(5), Handle(3), true));
    assert_eq!(order(&s), [1, 2, 3, 5, 4]);
    assert_eq!(
        s.iter_rev().map(|e| e.handle.0).collect::<Vec<_>>(),
        [4, 5, 3, 2, 1],
        "top down"
    );
    assert!(!s.move_next_to(Handle(5), Handle(5), true));
    assert!(!s.move_next_to(Handle(5), Handle(99), true));
    assert!(!s.move_next_to(Handle(99), Handle(5), true));
    assert_eq!(s.len(), 5);
    assert_eq!(s.neighbours(Handle(1)), Some((None, Some(Handle(2)))));
    assert_eq!(
        s.neighbours(Handle(5)),
        Some((Some(Handle(3)), Some(Handle(4))))
    );
    assert_eq!(s.neighbours(Handle(4)), Some((Some(Handle(5)), None)));
    assert_eq!(s.neighbours(Handle(77)), None);

    // Across chunks: the first and last entities of a chunk look into the
    // chunks beside it.
    let s = Store::from_items(lines(3000)).unwrap();
    let k = CHUNK_MAX as u64;
    assert_eq!(
        s.neighbours(Handle(k)),
        Some((Some(Handle(k - 1)), Some(Handle(k + 1))))
    );
    assert_eq!(
        s.neighbours(Handle(k + 1)),
        Some((Some(Handle(k)), Some(Handle(k + 2))))
    );
    assert_eq!(
        s.position(Handle(k + 1)).map(|p| (p.chunk, p.slot)),
        Some((1, 0))
    );
}

#[test]
fn oversized_chunks_are_split() {
    let mut s = Store::from_items(lines(3000)).unwrap();
    // Pile everything into the first chunk, above handle 1.
    for h in 1500..=3000 {
        assert!(s.move_next_to(Handle(h), Handle(1), true));
    }
    assert_eq!(s.len(), 3000);
    assert!(
        s.chunks().all(|c| c.len() <= 2 * CHUNK_MAX),
        "{:?}",
        chunk_sizes(&s)
    );
    let o = order(&s);
    assert_eq!(o.first(), Some(&1));
    assert_eq!(o.get(1), Some(&3000));
    for h in 1..=3000 {
        assert_eq!(s.get(Handle(h)).map(|e| e.handle.0), Some(h));
    }
    // The index followed the split: every line is found where it is.
    for h in [1u64, 1499, 1500, 2200, 3000] {
        let r = Rect::new([h as f64 - 0.1, 0.4], [h as f64 + 0.1, 0.6]);
        assert_eq!(s.crossing(&r), [Handle(h)], "line {h}");
    }
}

#[test]
fn stores_compare_by_their_entities_and_pointers_first() {
    let a = Store::from_items(lines(2500)).unwrap();
    let b = Store::from_items(lines(2500)).unwrap();
    assert_ne!(a.content_token(), b.content_token());
    assert!(a == b, "the same entities built twice");
    assert!(!a.same_as(&b));
    // Other chunks, the same entities.
    let c = Store::from_chunks([lines(10), lines(2500).split_off(10)]).unwrap();
    assert_eq!(chunk_sizes(&c), [10, 1024, 1466]);
    assert!(a == c);
    let mut d = a.clone();
    d.modify(Handle(2000), |e| e.layer = 1);
    assert!(a != d);
    d.modify(Handle(2000), |e| e.layer = 0);
    assert!(a == d, "edited back");
    let mut e = a.clone();
    e.remove(Handle(1));
    assert!(a != e);
}

#[test]
fn chunks_as_saved_are_kept_and_duplicates_refused() {
    let all = lines(3100);
    let s = Store::from_chunks([
        all[..10].to_vec(),
        Vec::new(),
        all[10..3010].to_vec(),
        all[3010..].to_vec(),
    ])
    .unwrap();
    // The empty chunk is left out, one of more than twice CHUNK_MAX split.
    assert_eq!(chunk_sizes(&s), [10, 1024, 1976, 90]);
    assert_eq!(order(&s), (1..=3100).collect::<Vec<u64>>());
    let twice = vec![
        line(7, [0.0, 0.0], [1.0, 0.0]),
        line(7, [0.0, 1.0], [1.0, 1.0]),
    ];
    assert_eq!(Store::from_items(twice).unwrap_err(), Handle(7));
    let apart = [lines(3), vec![line(2, [0.0, 0.0], [1.0, 0.0])]];
    assert_eq!(Store::from_chunks(apart).unwrap_err(), Handle(2));
}

#[test]
fn removing_many_keeps_the_draw_order_and_drops_empty_chunks() {
    let mut s = Store::from_items(lines(2100)).unwrap();
    let mut gone: Vec<Handle> = (1025..=2048).map(Handle).collect();
    gone.extend([Handle(3), Handle(2100), Handle(1), Handle(5000)]);
    let removed = s.remove_many(&gone);
    let removed: Vec<u64> = removed.iter().map(|e| e.handle.0).collect();
    let mut expected = vec![1, 3];
    expected.extend(1025..=2048);
    expected.push(2100);
    assert_eq!(removed, expected, "in draw order");
    assert_eq!(s.len(), 2100 - expected.len());
    assert_eq!(chunk_sizes(&s), [1022, 51], "the middle chunk emptied");
    assert!(!s.contains(Handle(1030)));
    assert!(s.contains(Handle(2)));
    assert_eq!(s.iter().count(), s.len());
}

#[test]
fn an_edit_that_keeps_the_extent_keeps_the_index() {
    let mut s = Store::from_items(lines(100)).unwrap();
    let before = s.chunk(0).map(|c| c.bounds());
    s.modify(Handle(50), |e| e.layer = 2);
    assert_eq!(s.chunk(0).map(|c| c.bounds()), before);
    assert_eq!(
        s.get(Handle(50)).unwrap().extent(),
        line(50, [50.0, 0.0], [50.0, 1.0]).extent()
    );
}
