// SPDX-License-Identifier: MIT
//! How much memory a solve will need, told from the number of elements
//! before there is a mesh (mitcad#6149), so that a study too large for the
//! solver is known while its element sizes are typed and not after it is
//! meshed.
//!
//! The counts are those of a mesh of tet10 elements that fills a compact
//! body evenly:
//!
//! - a tetrahedral mesh has about 5.5 elements for each corner node, and as
//!   many edges as corner nodes and elements together (Euler's formula), so
//!   about 1.36 nodes for each element inside the body, and more by its
//!   surface;
//! - a corner node shares an element with about 65 nodes and a mid-edge
//!   node with about 23, itself counted: about 29 on average.
//!
//! The iterative solver's need follows from these by the solver's own rule.
//! The direct solver's factor grows as the 4/3 power of the unknowns
//! (nested dissection of a body in three dimensions, George's result); its
//! constant depends on the shape and the ordering, so that number says how
//! large, not how much to the megabyte. A solve decides by its own mesh's
//! factor, never by this.

use crate::eigen::LanczosSettings;
use crate::modal::MODE_BYTES_PER_ELEMENT;
use crate::solver::{SolverChoice, iterative_bytes};

/// Nodes for each element inside a body.
const NODES_PER_ELEMENT: f64 = 1.36;
/// Nodes the surface of a compact body adds, for each element to the power
/// 2/3.
const SURFACE_NODES: f64 = 3.6;
/// Nodes that share an element with a node, itself counted, on average.
const NEIGHBOURS: f64 = 29.0;
/// The factor's entries for each unknown to the power 4/3.
const FACTOR_ENTRIES: f64 = 20.0;

/// The size of a system not assembled yet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemEstimate {
    /// The mesh's elements.
    pub elements: f64,
    /// The mesh's nodes.
    pub nodes: f64,
    /// The unknowns: the nodes' components.
    pub unknowns: f64,
    /// The matrix' stored entries.
    pub entries: f64,
}

impl SystemEstimate {
    /// The system of a mesh of `elements` elements with `components`
    /// unknowns at each node: three displacements, or one temperature.
    pub fn of(elements: f64, components: usize) -> Self {
        let elements = elements.max(0.0);
        let nodes = NODES_PER_ELEMENT * elements + SURFACE_NODES * elements.powf(2.0 / 3.0);
        let components = components as f64;
        let unknowns = nodes * components;
        Self {
            elements,
            nodes,
            unknowns,
            entries: unknowns * NEIGHBOURS * components,
        }
    }

    /// The bytes the iterative solver needs.
    pub fn iterative(&self) -> f64 {
        iterative_bytes(self.entries, self.unknowns)
    }

    /// The bytes the direct solver needs, about.
    pub fn direct(&self) -> f64 {
        8.0 * FACTOR_ENTRIES * self.unknowns.powf(4.0 / 3.0)
    }

    /// The bytes the solver `choice` picks needs: what a model that does not
    /// fit is refused with.
    pub fn solve(&self, choice: SolverChoice) -> f64 {
        match choice {
            SolverChoice::Iterative => self.iterative(),
            SolverChoice::Direct => self.direct(),
            SolverChoice::Auto => self.iterative().min(self.direct()),
        }
    }

    /// The bytes a modal or buckling analysis of `modes` modes needs, which
    /// takes the direct solver: two factors, the vectors of its basis and
    /// the matrices. The modes' own results are [`Self::shapes`].
    pub fn eigen(&self, modes: usize) -> f64 {
        // As the analysis' own check with a block for one free body.
        const BLOCK: usize = 6;
        let vectors = LanczosSettings::new(modes, BLOCK).basis_size(self.unknowns as usize) + BLOCK;
        2.0 * self.direct() + 2.0 * vectors as f64 * self.unknowns * 8.0 + 3.0 * self.entries * 16.0
    }

    /// The bytes the results of `modes` modes take after they are found:
    /// their vectors, displacements, strains and stresses, beside the
    /// matrices.
    pub fn shapes(&self, modes: usize) -> f64 {
        let mode =
            self.unknowns * 8.0 + self.nodes * 24.0 + self.elements * MODE_BYTES_PER_ELEMENT as f64;
        3.0 * self.entries * 16.0 + modes as f64 * mode
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cube_of_cells_has_the_nodes_estimated() {
        // n³ cells of six elements have (2n + 1)³ nodes.
        for n in [5.0_f64, 10.0, 40.0] {
            let nodes = (2.0 * n + 1.0).powi(3);
            let estimate = SystemEstimate::of(6.0 * n.powi(3), 3);
            assert!(
                (estimate.nodes / nodes - 1.0).abs() < 0.12,
                "{n}: {} and {nodes}",
                estimate.nodes
            );
            assert_eq!(estimate.unknowns, 3.0 * estimate.nodes);
        }
    }

    #[test]
    fn a_larger_mesh_needs_more_and_the_direct_solver_most() {
        let small = SystemEstimate::of(1_000.0, 3);
        let large = SystemEstimate::of(1_000_000.0, 3);
        for choice in [
            SolverChoice::Auto,
            SolverChoice::Direct,
            SolverChoice::Iterative,
        ] {
            assert!(large.solve(choice) > 500.0 * small.solve(choice));
        }
        assert_eq!(large.solve(SolverChoice::Auto), large.iterative());
        assert!(large.direct() > large.iterative());
        assert!(large.eigen(8) > 2.0 * large.direct());
        // Strain and stress at ten nodes: 960 bytes an element and mode, so
        // 200 modes of a million elements take 192 GB and more.
        assert!(large.shapes(200) > 192e9 && large.shapes(200) < 250e9);
        // Heat has one unknown a node.
        assert!(SystemEstimate::of(1_000_000.0, 1).iterative() < large.iterative() / 5.0);
        assert_eq!(SystemEstimate::of(0.0, 3).solve(SolverChoice::Auto), 0.0);
    }
}
