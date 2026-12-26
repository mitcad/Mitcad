// SPDX-License-Identifier: MIT
//! The documents one import has imported for references (mitcad#229,
//! mitcad#2449), shared by the threads that import them side by side: each
//! once, or why it could not be. Generic over what an imported document
//! is, so that it lives here, below the bridges that hold the documents
//! (`core/ffi-imports/src/f3d_references.rs`), where its tests run (mitcad#4444).

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// A document imported, or why it could not be.
pub type ImportedOrWhy<T> = Result<T, String>;

/// The documents one import has imported for references, by their keys
/// (the bridges' `<canonical file>!<design label>`): each once, or why it
/// could not be. Documents are imported side by side (mitcad#2449): one
/// being imported by another thread is waited for, not imported again.
pub struct ReferenceCache<T>(Arc<(Mutex<CacheState<T>>, Condvar)>);

impl<T> Clone for ReferenceCache<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Default for ReferenceCache<T> {
    fn default() -> Self {
        Self(Arc::new((
            Mutex::new(CacheState::default()),
            Condvar::new(),
        )))
    }
}

/// What a [`ReferenceCache`] knows.
struct CacheState<T> {
    /// The documents imported, or why not.
    done: HashMap<String, ImportedOrWhy<T>>,
    /// Those being imported now.
    pending: HashSet<String>,
    /// What each design being imported waits for: the documents it is
    /// importing or waiting on another thread to import. Waiting where
    /// this leads back to the waiting design would never end (designs that
    /// refer to each other, imported from two sides at once).
    waits: HashMap<String, Vec<String>>,
}

impl<T> Default for CacheState<T> {
    fn default() -> Self {
        Self {
            done: HashMap::new(),
            pending: HashSet::new(),
            waits: HashMap::new(),
        }
    }
}

impl<T> CacheState<T> {
    /// Whether `from` waits, directly or through others, for `to`.
    fn reaches(&self, from: &str, to: &str) -> bool {
        let mut seen = HashSet::new();
        let mut todo = vec![from];
        while let Some(k) = todo.pop() {
            if k == to {
                return true;
            }
            if seen.insert(k) {
                todo.extend(self.waits.get(k).into_iter().flatten().map(String::as_str));
            }
        }
        false
    }

    fn unwait(&mut self, waiter: &str, key: &str) {
        if let Some(list) = self.waits.get_mut(waiter) {
            if let Some(i) = list.iter().position(|k| k == key) {
                list.remove(i);
            }
            if list.is_empty() {
                self.waits.remove(waiter);
            }
        }
    }
}

impl<T> std::fmt::Debug for ReferenceCache<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = self.0.0.lock().map_or(0, |m| m.done.len());
        write!(f, "ReferenceCache({n} documents)")
    }
}

/// Marks a document imported when its import ends, also by a panic (then
/// as failed), so that no thread waits for it for ever.
struct Finish<'a, T> {
    cache: &'a ReferenceCache<T>,
    waiter: &'a str,
    key: &'a str,
    result: Option<ImportedOrWhy<T>>,
}

impl<T> Drop for Finish<'_, T> {
    fn drop(&mut self) {
        let result = self
            .result
            .take()
            .unwrap_or_else(|| Err("its import stopped".to_owned()));
        let (lock, ready) = &*self.cache.0;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        state.pending.remove(self.key);
        state.done.insert(self.key.to_owned(), result);
        state.unwait(self.waiter, self.key);
        ready.notify_all();
    }
}

impl<T: Clone> ReferenceCache<T> {
    /// The document `key` that the import of the design `waiter` needs:
    /// imported before, else imported here with `import` (then true), else
    /// waited for while another thread imports it. Where waiting would
    /// never end (the other import waits, through others, for `waiter`),
    /// it is refused as a document that refers back to a design being
    /// imported, as the import refuses a design on its own stack.
    pub fn get_or_import(
        &self,
        waiter: &str,
        key: &str,
        import: impl FnOnce() -> ImportedOrWhy<T>,
    ) -> (ImportedOrWhy<T>, bool) {
        let (lock, ready) = &*self.0;
        let mut state = lock.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            if let Some(done) = state.done.get(key) {
                return (done.clone(), false);
            }
            if !state.pending.contains(key) {
                break;
            }
            if state.reaches(key, waiter) {
                return (
                    Err("it refers back to a design being imported".to_owned()),
                    false,
                );
            }
            state
                .waits
                .entry(waiter.to_owned())
                .or_default()
                .push(key.to_owned());
            state = ready.wait(state).unwrap_or_else(PoisonError::into_inner);
            state.unwait(waiter, key);
        }
        state.pending.insert(key.to_owned());
        state
            .waits
            .entry(waiter.to_owned())
            .or_default()
            .push(key.to_owned());
        drop(state);
        let mut finish = Finish {
            cache: self,
            waiter,
            key,
            result: None,
        };
        let result = import();
        finish.result = Some(result.clone());
        drop(finish);
        (result, true)
    }
}

#[cfg(test)]
mod tests {
    //! The cache of the documents imported for references, as threads
    //! import them side by side (mitcad#2449); failed imports stand for
    //! imported documents. In the bridges' crate, where they were first,
    //! the tests never ran (mitcad#4444).
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    /// A cache of documents that are numbers here.
    type Cache = ReferenceCache<u32>;

    fn why(result: &ImportedOrWhy<u32>) -> String {
        match result {
            Ok(_) => "imported".to_owned(),
            Err(why) => why.clone(),
        }
    }

    #[test]
    fn a_document_is_imported_once() {
        let cache = Cache::default();
        let (first, fresh) = cache.get_or_import("design", "part", || Err("made".to_owned()));
        assert_eq!((why(&first), fresh), ("made".to_owned(), true));
        let (again, fresh) = cache.get_or_import("other", "part", || panic!("imported twice"));
        assert_eq!((why(&again), fresh), ("made".to_owned(), false));
        // An imported one, and a clone of the cache shares it.
        let shared = cache.clone();
        assert_eq!(
            cache.get_or_import("design", "body", || Ok(7)),
            (Ok(7), true)
        );
        assert_eq!(
            shared.get_or_import("other", "body", || panic!("imported twice")),
            (Ok(7), false)
        );
        assert_eq!(format!("{shared:?}"), "ReferenceCache(2 documents)");
    }

    #[test]
    fn a_document_another_thread_imports_is_waited_for() {
        let cache = Cache::default();
        let (started, has_started) = mpsc::channel();
        let (go, may_go) = mpsc::channel::<()>();
        std::thread::scope(|scope| {
            let c = &cache;
            let first = scope.spawn(move || {
                c.get_or_import("design", "part", || {
                    started.send(()).unwrap();
                    may_go.recv().unwrap();
                    Err("made by the first".to_owned())
                })
            });
            has_started.recv().unwrap();
            let second = scope
                .spawn(move || c.get_or_import("assembly", "part", || panic!("imported twice")));
            // (The second waits; it cannot end before the first.)
            std::thread::sleep(Duration::from_millis(50));
            assert!(!second.is_finished());
            go.send(()).unwrap();
            let (first, fresh) = first.join().unwrap();
            assert_eq!((why(&first), fresh), ("made by the first".to_owned(), true));
            let (second, fresh) = second.join().unwrap();
            assert_eq!(
                (why(&second), fresh),
                ("made by the first".to_owned(), false)
            );
        });
    }

    #[test]
    fn documents_that_refer_to_each_other_do_not_wait_for_ever() {
        // Two threads import `a` and `b`, and each needs the other inside:
        // one of them waits, the other is refused as a design that refers
        // back, and both end.
        let cache = Cache::default();
        let (a_started, a_has_started) = mpsc::channel();
        let (b_started, b_has_started) = mpsc::channel();
        std::thread::scope(|scope| {
            let c = &cache;
            let a = scope.spawn(move || {
                c.get_or_import("design", "a", || {
                    a_started.send(()).unwrap();
                    b_has_started.recv().unwrap();
                    c.get_or_import("a", "b", || panic!("b imported twice")).0
                })
            });
            let b = scope.spawn(move || {
                c.get_or_import("design", "b", || {
                    b_started.send(()).unwrap();
                    a_has_started.recv().unwrap();
                    c.get_or_import("b", "a", || panic!("a imported twice")).0
                })
            });
            let (a, _) = a.join().unwrap();
            let (b, _) = b.join().unwrap();
            let refused = "it refers back to a design being imported".to_owned();
            assert!(
                why(&a) == refused || why(&b) == refused,
                "{} / {}",
                why(&a),
                why(&b)
            );
        });
    }
}
