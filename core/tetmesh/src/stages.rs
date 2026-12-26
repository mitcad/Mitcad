// SPDX-License-Identifier: MIT
//! How long each part of a body's meshing took, on standard error as it
//! ends, when `MITCAD_MESH_STAGES` is set (mitcad#5949): the comparison with
//! the reference meshes prints them for every body, one stopped at its time
//! limit too, whose last line says which part it did not finish. The
//! diagnosis ([`crate::diagnosis`]) times the volume mesher's own stages and
//! takes everything after it as one.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

thread_local! {
    /// When the part under way began; none when nothing is to be said.
    static SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
    /// What the pieces of the part under way took so far ([`piece`]).
    static PIECES: RefCell<Vec<(&'static str, Duration)>> = const { RefCell::new(Vec::new()) };
}

/// A body's meshing begins on this thread.
pub(crate) fn begin() {
    let wanted = std::env::var_os("MITCAD_MESH_STAGES").is_some_and(|v| !v.is_empty());
    PIECES.with_borrow_mut(Vec::clear);
    SINCE.set(wanted.then(Instant::now));
}

/// A piece of the part under way, from [`piece`] until it is dropped.
pub(crate) struct Piece(Option<(&'static str, Instant)>);

/// A piece of the part under way begins: its time is added to that of the
/// others called `name` and said with the part's ([`mark`]), as the
/// surface's sizing goes over the same steps many times (mitcad#6539). A
/// piece within another counts in both.
pub(crate) fn piece(name: &'static str) -> Piece {
    Piece(SINCE.get().map(|_| (name, Instant::now())))
}

impl Drop for Piece {
    fn drop(&mut self) {
        let Some((name, began)) = self.0 else {
            return;
        };
        let took = began.elapsed();
        PIECES.with_borrow_mut(|pieces| {
            if let Some((_, sum)) = pieces.iter_mut().find(|(known, _)| *known == name) {
                *sum += took;
            } else {
                pieces.push((name, took));
            }
        });
    }
}

/// The part `name` ends here, and the next begins; its pieces follow it as
/// `<name>/<piece>`. A name is a label in one word, not a message to
/// translate.
pub(crate) fn mark(name: &str) {
    if let Some(since) = SINCE.get() {
        eprintln!("mesh stage: {name} {:.1} s", since.elapsed().as_secs_f64());
        for (piece, took) in PIECES.take() {
            eprintln!("mesh stage: {name}/{piece} {:.1} s", took.as_secs_f64());
        }
        SINCE.set(Some(Instant::now()));
    }
}
