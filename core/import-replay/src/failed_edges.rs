// SPDX-License-Identifier: MIT
//! Which fillet and chamfer definitions fail as one before them did.
//!
//! The geometry kernel builds a rounding or bevel contour by contour, so
//! where it fails on some edges it fails on more of them too: a definition
//! with every edge of one that failed is not evaluated.
//!
//! Not so where the failure is that the bevel is wider than the face beside
//! its edge and does not meet the face beyond it (mitcad#6219). What it
//! meets there can be the bevel of the edge beyond: on a shaft's end the
//! rim's arcs on both sides of a flat shallower than the bevel have one
//! bevel across the flat. The file names one of the arcs, and its history
//! state has the bevel on both. The named arc alone fails, and the
//! definition with the edges whose dressup the state has builds, but it was
//! left out for holding the edge that failed.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::{Candidate, dressup_edges};

/// The start of the note of the definition with every edge whose dressup
/// the item's history state has ([`Importer::dressup`](crate::Importer)).
const EDGES_OF_A_STATE: &str = "edges whose dressup ASM history state";

/// A fillet or chamfer definition that failed.
struct Failed {
    /// The definition without its edges.
    shape: Value,
    /// Its edges, by body.
    edges: BTreeSet<String>,
    /// Whether it ended at nothing beyond a face narrower than itself.
    meets_nothing: bool,
}

/// The fillet and chamfer definitions of an item that failed so far.
#[derive(Default)]
pub(crate) struct FailedEdges(Vec<Failed>);

impl FailedEdges {
    /// Remembers that `c` failed with `error`, where it is one fillet or
    /// chamfer and more edges would fail as well.
    pub(crate) fn add(&mut self, c: &Candidate, error: &str) {
        // More edges can end a rounding at a vertex, or take the rest of a
        // tangent chain.
        if error.contains("vertex") || error.contains("continues tangentially") {
            return;
        }
        if let Some((shape, edges)) = dressup_edges(c) {
            self.0.push(Failed {
                shape,
                edges,
                // (`overflow_failure` in `geometry/src/cutouts.cpp`: "is
                // wider than face …, and cannot meet face … beyond it".)
                meets_nothing: error.contains("cannot meet"),
            });
        }
    }

    /// Whether `c` has every edge of a definition that failed, and would
    /// fail as that one did.
    pub(crate) fn fails_too(&self, c: &Candidate) -> bool {
        let Some((shape, edges)) = dressup_edges(c) else {
            return false;
        };
        let of_a_state = c
            .note
            .as_deref()
            .is_some_and(|note| note.starts_with(EDGES_OF_A_STATE));
        self.0.iter().any(|failed| {
            failed.shape == shape
                && failed.edges.is_subset(&edges)
                && !(failed.meets_nothing && of_a_state && failed.edges.len() < edges.len())
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const WIDER: &str = "the chamfer of edge E1 is wider than face F1, which it would take away, \
                         and cannot meet face F2 beyond it (the geometry kernel: the chamfer \
                         would leave the body open)";

    fn chamfer(edges: &[&str], distance: f64, note: &str) -> Candidate {
        let mut c = Candidate::new(json!({"type": "chamfer", "body": "F2.b0",
            "sets": [{"edges": edges, "size": {"type": "equal_distance", "distance": distance}}]}));
        c.note = Some(note.to_owned());
        c
    }

    fn named(edges: &[&str]) -> Candidate {
        chamfer(edges, 2.0, "edges found by their names in the file")
    }

    fn of_the_state(edges: &[&str]) -> Candidate {
        chamfer(edges, 2.0, "edges whose dressup ASM history state 6 has")
    }

    #[test]
    fn more_edges_fail_as_the_ones_before() {
        let mut failed = FailedEdges::default();
        assert!(!failed.fails_too(&named(&["E1"])));
        failed.add(&named(&["E1", "E2"]), "chamfer failed");
        assert!(failed.fails_too(&named(&["E1", "E2"])));
        assert!(failed.fails_too(&of_the_state(&["E1", "E2", "E3"])));
        // Fewer or other edges, or another size: not known.
        assert!(!failed.fails_too(&named(&["E1"])));
        assert!(!failed.fails_too(&named(&["E1", "E3"])));
        assert!(!failed.fails_too(&chamfer(&["E1", "E2"], 3.0, "")));
    }

    #[test]
    fn a_bevel_that_met_nothing_is_tried_with_the_states_edges() {
        let mut failed = FailedEdges::default();
        failed.add(&named(&["E1", "E2"]), WIDER);
        assert!(!failed.fails_too(&of_the_state(&["E1", "E2", "E3"])));
        // The same edges, or more that the state does not show bevelled.
        assert!(failed.fails_too(&of_the_state(&["E1", "E2"])));
        let looser = "edges found against ASM history state 6";
        assert!(failed.fails_too(&chamfer(&["E1", "E2", "E3"], 2.0, looser)));
        // Once the state's edges failed too, more of them are left out.
        failed.add(&of_the_state(&["E1", "E2", "E3"]), WIDER);
        assert!(failed.fails_too(&of_the_state(&["E1", "E2", "E3"])));
    }

    #[test]
    fn a_failure_at_a_vertex_says_nothing_of_more_edges() {
        let mut failed = FailedEdges::default();
        failed.add(&named(&["E1"]), "chamfer failed at a vertex");
        failed.add(&named(&["E1"]), "the edge continues tangentially");
        assert!(!failed.fails_too(&named(&["E1", "E2"])));
    }
}
