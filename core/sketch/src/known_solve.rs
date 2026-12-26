// SPDX-License-Identifier: MIT
//! A solve kept with what it was made from (mitcad#6627).
//!
//! Adding one constraint asks for the solved sketch several times: whether
//! older constraints are implied now, whether the new one is needed, the
//! solve that finishes the edit, and the recompute after it. All but the
//! solve before the change are of one definition with one set of values. A
//! [`KnownSolve`] answers the later ones:
//!
//! - [`crate::edit::SketchEdit::solved`] keeps its last solve and answers
//!   from it while the definition and the values are those it was made for;
//!   a drag's solve (mitcad#679) is kept in the same place, for the
//!   definition the drag left.
//! - [`crate::edit::SketchEdit::finish_with_solve`] gives the solve whose
//!   solution it stored, for the definition as stored, and the recompute
//!   takes it instead of solving again from the stored solution.
//!
//! What a solve depends on is compared, not told by whoever changes it: the
//! whole definition (the source joins of its offsets among it, which no
//! file has) and every parameter value the solve read, by its bits. The
//! definition's equality leaves out only what is no geometry (its steps, a
//! font file chosen in this session). A parameter the solve did not read
//! cannot change it.

use crate::def::SketchDef;
use crate::parameters::{ParamId, Parameters};
use crate::solve::{Goal, SolveError, Solved};

/// The parameters a solve read, in the order it read them, with the bits
/// of their values ([`Parameters::read_bits`]).
pub(crate) type ValuesRead = Vec<(ParamId, Option<u64>)>;

/// Solves `def` with `params`' values, pulling `goals` (a drag) when there
/// are any; and what it read of `params`.
pub(crate) fn solve_reading(
    def: &SketchDef,
    params: &Parameters,
    goals: &[Goal],
) -> (Result<Solved, SolveError>, ValuesRead) {
    let mut reads = ValuesRead::new();
    let solved = def.solve_goals(
        &mut |id| {
            reads.push((id, params.read_bits(id)));
            params
                .value(id)
                .ok_or_else(|| format!("parameter {} does not exist", params.name(id)))
        },
        &|id| params.name(id),
        goals,
    );
    (solved, reads)
}

/// A sketch's solve with the definition and the values it was made for.
#[derive(Debug, Clone, PartialEq)]
pub struct KnownSolve {
    def: SketchDef,
    reads: ValuesRead,
    solved: Solved,
    /// A drag's solve, for the definition the drag left. It leaves the free
    /// ends of the offsets made by constraints where the drag had them
    /// (mitcad#2277), and the next solve places them: with offsets it is
    /// not what a solve of the definition gives.
    dragged: bool,
}

impl KnownSolve {
    pub(crate) fn new(def: SketchDef, reads: ValuesRead, solved: Solved) -> Self {
        Self {
            def,
            reads,
            solved,
            dragged: false,
        }
    }

    /// The solve of a drag that left `def`.
    pub(crate) fn of_drag(def: SketchDef, reads: ValuesRead, solved: Solved) -> Self {
        Self {
            dragged: true,
            ..Self::new(def, reads, solved)
        }
    }

    /// Whether it was made for this definition with these values.
    pub fn is_of(&self, def: &SketchDef, params: &Parameters) -> bool {
        self.reads
            .iter()
            .all(|(id, bits)| params.read_bits(*id) == *bits)
            && self.def == *def
    }

    pub(crate) fn is_drag(&self) -> bool {
        self.dragged
    }

    /// Whether it is what a solve of its definition gives: a drag's is not
    /// always, with offsets.
    pub(crate) fn is_settled(&self) -> bool {
        !self.dragged || self.def.offsets.is_empty()
    }

    pub fn solved(&self) -> &Solved {
        &self.solved
    }

    /// The parameters the solve read, in its order.
    pub fn parameters(&self) -> impl Iterator<Item = ParamId> + '_ {
        self.reads.iter().map(|(id, _)| *id)
    }

    /// The same solve as the one of `def`, the definition its solution was
    /// stored in: a solve that starts from its own solution stays there.
    /// What the positions before it did not meet
    /// ([`crate::solve::SketchStatus::stored_violations`]) the solution
    /// meets.
    pub(crate) fn stored_in(mut self, def: SketchDef) -> Self {
        self.def = def;
        self.solved.status.stored_violations.clear();
        self
    }
}
