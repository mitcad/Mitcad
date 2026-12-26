// SPDX-License-Identifier: MIT
//! Work over a sparse matrix' rows on the machine's cores (mitcad#6544): how
//! many threads it is worth, the rows cut into parts of about as many stored
//! entries, and the parts written side by side. Every row's result depends on
//! the row alone, so it is the same on any number of threads. [`map`] shares
//! other work, item by item.
//!
//! An iterative solve shares its work thousands of times, once for each color
//! of each sweep, a millisecond or less each time. It runs in a pool of its
//! own ([`in_pool`], mitcad#7015), whose threads stay and take the parts that
//! wait: a part no other thread has taken is done by the one that waits for
//! it. Threads started for each share had all to be given a core before the
//! share was done, which on a busy machine can take longer than the work.

use std::ops::Range;
use std::sync::OnceLock;

/// The most threads one product or sweep uses: past this the memory's speed,
/// not the cores, decides how fast a sparse matrix is read.
const MAX_THREADS: usize = 8;

/// The stored entries that make a thread worth starting (some tenths of a
/// millisecond of work).
const ENTRIES_PER_THREAD: usize = 100_000;

/// The threads for work over `entries` stored entries: one for a small
/// matrix.
pub(crate) fn threads(entries: usize) -> usize {
    workers(entries, ENTRIES_PER_THREAD)
}

/// The threads for `count` items of which `each` make a thread worth
/// starting.
pub(crate) fn workers(count: usize, each: usize) -> usize {
    static CORES: OnceLock<usize> = OnceLock::new();
    let cores = *CORES.get_or_init(|| {
        std::thread::available_parallelism()
            .map_or(1, |n| n.get())
            .clamp(1, MAX_THREADS)
    });
    (count / each).clamp(1, cores)
}

/// `0..count` cut into at most `parts` ranges of about the same weight, none
/// of them empty; `before(k)` is the weight of the items before `k`
/// (ascending, for `k` up to `count`).
pub(crate) fn split(
    count: usize,
    parts: usize,
    before: impl Fn(usize) -> usize,
) -> Vec<Range<usize>> {
    let parts = parts.max(1);
    let (origin, total) = (before(0), before(count) - before(0));
    let mut ranges = Vec::with_capacity(parts);
    let mut first = 0;
    for part in 1..=parts {
        let end = if part == parts {
            count
        } else {
            // The first item with at least this part's share before it.
            let share = origin + total / parts * part;
            let (mut low, mut high) = (first, count);
            while low < high {
                let middle = low + (high - low) / 2;
                if before(middle) < share {
                    low = middle + 1;
                } else {
                    high = middle;
                }
            }
            low
        };
        if end > first {
            ranges.push(first..end);
            first = end;
        }
    }
    ranges
}

/// Runs `work`, whose products and sweeps go over about `entries` stored
/// entries each, in a pool of as many threads as they are worth
/// ([`threads`]); on the calling thread when that is one, or when no threads
/// are to be had. Each call has a pool of its own, so that no solve waits for
/// another's.
pub(crate) fn in_pool<R: Send>(entries: usize, work: impl FnOnce() -> R + Send) -> R {
    let threads = threads(entries);
    if threads <= 1 {
        return work();
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .thread_name(|index| format!("fea-solve-{index}"))
        .build();
    match pool {
        Ok(pool) => pool.install(work),
        Err(_) => work(),
    }
}

/// `f(part, slice)` for each part of `out`, side by side: part `k` is
/// `out[ends[k − 1]..ends[k]]`. In a pool ([`in_pool`]) its threads take the
/// parts; elsewhere a thread is started for each but the last one, which the
/// calling thread works on.
pub(crate) fn for_parts(out: &mut [f64], ends: &[usize], f: impl Fn(usize, &mut [f64]) + Sync) {
    let f = &f;
    if rayon::current_thread_index().is_some() {
        join_parts(out, ends, 0, 0, f);
        return;
    }
    std::thread::scope(|scope| {
        let mut rest = out;
        let mut begin = 0;
        for (part, &end) in ends.iter().enumerate() {
            let (slice, tail) = std::mem::take(&mut rest).split_at_mut(end - begin);
            rest = tail;
            begin = end;
            if part + 1 == ends.len() {
                f(part, slice);
            } else {
                scope.spawn(move || f(part, slice));
            }
        }
    });
}

/// `f(item)` of every item of `range`, in their order, on `workers` threads.
pub(crate) fn map<T: Send>(
    range: Range<usize>,
    workers: usize,
    f: impl Fn(usize) -> T + Sync,
) -> Vec<T> {
    let parts = split(range.len(), workers, |item| item);
    if parts.len() <= 1 {
        return range.map(f).collect();
    }
    let (f, first) = (&f, range.start);
    std::thread::scope(|scope| {
        let running: Vec<_> = parts
            .into_iter()
            .map(|part| scope.spawn(move || part.map(|item| f(first + item)).collect::<Vec<T>>()))
            .collect();
        let mut out = Vec::with_capacity(range.len());
        for part in running {
            match part.join() {
                Ok(done) => out.extend(done),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        out
    })
}

/// [`for_parts`] on a pool's thread: `out` is the parts `ends` belong to, the
/// first of them part `first`, which begins at `begin`.
fn join_parts<F: Fn(usize, &mut [f64]) + Sync>(
    out: &mut [f64],
    ends: &[usize],
    first: usize,
    begin: usize,
    f: &F,
) {
    match ends {
        [] => {}
        [_] => f(first, out),
        _ => {
            let half = ends.len() / 2;
            let middle = ends[half - 1];
            let (left, right) = out.split_at_mut(middle - begin);
            rayon::join(
                || join_parts(left, &ends[..half], first, begin, f),
                || join_parts(right, &ends[half..], first + half, middle, f),
            );
        }
    }
}

/// `f(row, value)` for every row of `out`, the rows of a matrix whose
/// entries start at `row_start` (one more entry than rows), in parallel when
/// the matrix is large.
pub(crate) fn for_rows(out: &mut [f64], row_start: &[usize], f: impl Fn(usize, &mut f64) + Sync) {
    let rows = out.len();
    let ranges = split(rows, threads(row_start[rows] - row_start[0]), |row| {
        row_start[row]
    });
    if ranges.len() <= 1 {
        for (row, value) in out.iter_mut().enumerate() {
            f(row, value);
        }
        return;
    }
    let ends: Vec<usize> = ranges.iter().map(|range| range.end).collect();
    for_parts(out, &ends, |part, slice| {
        for (row, value) in ranges[part].clone().zip(slice) {
            f(row, value);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_cover_every_item_once_and_weigh_about_the_same() {
        // Item k weighs k + 1.
        let before = |k: usize| k * (k + 1) / 2;
        for count in [0, 1, 2, 7, 1000] {
            for parts in [1, 2, 3, 8] {
                let ranges = split(count, parts, before);
                assert!(ranges.len() <= parts);
                let mut next = 0;
                for range in &ranges {
                    assert_eq!(range.start, next);
                    assert!(range.end > range.start);
                    next = range.end;
                }
                assert_eq!(next, count, "{count} items in {parts} parts");
                if count == 1000 {
                    let share = before(count) / parts;
                    for range in &ranges {
                        let weight = before(range.end) - before(range.start);
                        assert!(weight.abs_diff(share) <= 2 * count, "{weight} of {share}");
                    }
                }
            }
        }
        // Everything in one item: one part.
        let lump = split(5, 4, |k| if k > 2 { 100 } else { 0 });
        assert_eq!(lump.last().map(|range| range.end), Some(5));
        assert!(lump.iter().all(|range| !range.is_empty()));
    }

    #[test]
    fn the_items_keep_their_order_on_any_number_of_threads() {
        for workers in [1, 2, 3, 8] {
            let squares = map(5..105, workers, |item| item * item);
            assert_eq!(squares.len(), 100, "{workers} threads");
            assert!(
                squares
                    .iter()
                    .zip(5..)
                    .all(|(square, k): (&usize, usize)| *square == k * k)
            );
            assert!(map(7..7, workers, |item| item).is_empty());
        }
    }

    #[test]
    fn the_parts_are_written_where_they_belong() {
        let mut out = vec![0.0; 10];
        for_parts(&mut out, &[3, 4, 10], |part, slice| {
            slice.iter_mut().for_each(|value| *value = part as f64);
        });
        assert_eq!(out, [0.0, 0.0, 0.0, 1.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0]);
        // A matrix large enough for several threads, a thousand entries a row.
        let start: Vec<usize> = (0..=1000).map(|row| row * 1000).collect();
        let mut out = vec![0.0; 1000];
        for_rows(&mut out, &start, |row, value| *value = row as f64);
        assert!(out.iter().enumerate().all(|(row, v)| *v == row as f64));
    }

    #[test]
    fn a_pool_writes_the_same_parts() {
        // Parts of every count, one of them empty.
        for ends in [
            vec![],
            vec![4],
            vec![3, 4, 10],
            vec![2, 2, 5, 6, 7, 8, 9, 12],
        ] {
            let fill = || {
                let mut out = vec![-1.0; ends.last().copied().unwrap_or(0)];
                for_parts(&mut out, &ends, |part, slice| {
                    for (at, value) in slice.iter_mut().enumerate() {
                        *value = (100 * part + at) as f64;
                    }
                });
                out
            };
            assert_eq!(in_pool(1_000_000, fill), fill(), "{ends:?}");
        }
        // The rows of a large matrix; the pool is there for as much work only
        // as is worth it.
        let start: Vec<usize> = (0..=1000).map(|row| row * 1000).collect();
        let rows = || {
            let mut out = vec![0.0; 1000];
            for_rows(&mut out, &start, |row, value| *value = (row as f64).sqrt());
            (out, rayon::current_thread_index().is_some())
        };
        let (alone, pooled) = rows();
        assert!(!pooled);
        assert_eq!(
            in_pool(1_000_000, rows),
            (alone.clone(), threads(1_000_000) > 1)
        );
        assert_eq!(in_pool(1000, rows), (alone, false));
    }
}
