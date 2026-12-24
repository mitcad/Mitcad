// SPDX-License-Identifier: MIT
//! Work on many records at once (mitcad#6084): a large project has tens of
//! thousands of element records, each walked by itself.

use std::sync::atomic::{AtomicUsize, Ordering};

/// The most threads reading takes.
const THREADS: usize = 8;

/// Items a thread takes at a time: a record takes microseconds.
const RUN: usize = 64;

/// The stack of a thread: records nest (`walk`'s depth limit), as deep as
/// on a program's first thread.
const STACK: usize = 8 << 20;

/// `work` done on each item, on several threads where there are more items
/// than one, the results in the items' order. A panic in `work` goes on in
/// the caller.
pub(crate) fn each<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(THREADS)
        .min(items.len());
    if threads <= 1 {
        return items.iter().map(work).collect();
    }
    // (Few items, such as partitions, are large ones: one at a time.)
    let run = (items.len() / (threads * 4)).clamp(1, RUN);
    let next = AtomicUsize::new(0);
    let take = || {
        let mut done: Vec<(usize, Vec<R>)> = Vec::new();
        loop {
            let at = next.fetch_add(run, Ordering::Relaxed);
            let Some(rest) = items.get(at..).filter(|rest| !rest.is_empty()) else {
                break done;
            };
            done.push((at, rest.iter().take(run).map(&work).collect()));
        }
    };
    let mut done: Vec<(usize, Vec<R>)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (1..threads)
            .filter_map(|_| {
                std::thread::Builder::new()
                    .name("mitcad-rvt-reader".to_owned())
                    .stack_size(STACK)
                    .spawn_scoped(scope, take)
                    .ok()
            })
            .collect();
        let mut done = take();
        for worker in workers {
            done.extend(
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            );
        }
        done
    });
    done.sort_unstable_by_key(|(at, _)| *at);
    done.into_iter().flat_map(|(_, results)| results).collect()
}

#[cfg(test)]
mod tests {
    use super::each;

    #[test]
    fn the_results_are_in_the_items_order() {
        for count in [0usize, 1, 2, 7, 63, 64, 65, 5000] {
            let items: Vec<usize> = (0..count).collect();
            let doubled: Vec<usize> = items.iter().map(|i| i * 2).collect();
            assert_eq!(each(&items, |i| i * 2), doubled, "{count} items");
        }
    }

    #[test]
    fn a_panic_goes_on_in_the_caller() {
        let items: Vec<usize> = (0..1000).collect();
        let result = std::panic::catch_unwind(|| each(&items, |i| assert_ne!(*i, 700)));
        assert!(result.is_err());
    }
}
