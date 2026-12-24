// SPDX-License-Identifier: MIT
//! How long each part of a body's meshing took, on standard error as it
//! ends, when `MITCAD_MESH_STAGES` is set (mitcad#5949): the comparison with
//! the reference meshes prints them for every body, one stopped at its time
//! limit too, whose last line says which part it did not finish. The
//! diagnosis ([`crate::diagnosis`]) times the volume mesher's own stages and
//! takes everything after it as one.

use std::cell::Cell;
use std::time::Instant;

thread_local! {
    /// When the part under way began; none when nothing is to be said.
    static SINCE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// A body's meshing begins on this thread.
pub(crate) fn begin() {
    let wanted = std::env::var_os("MITCAD_MESH_STAGES").is_some_and(|v| !v.is_empty());
    SINCE.set(wanted.then(Instant::now));
}

/// The part `name` ends here, and the next begins. A name is a label in one
/// word, not a message to translate.
pub(crate) fn mark(name: &str) {
    if let Some(since) = SINCE.get() {
        eprintln!("mesh stage: {name} {:.1} s", since.elapsed().as_secs_f64());
        SINCE.set(Some(Instant::now()));
    }
}
