// SPDX-License-Identifier: MIT
//! Linear solvers behind one interface (mitcad#1335, section 6), chosen
//! automatically by the memory they need:
//!
//! - **Direct:** a sparse LDLᵀ factorisation by faer (MIT, mitcad#3331):
//!   an approximate minimum degree ordering of the nodes (rows of one
//!   pattern, mitcad#6544) keeps the factor's fill small,
//!   a symbolic analysis gives the factor's pattern and so its exact size
//!   before any number of it is computed, and the numeric factorisation
//!   runs column by column or by supernodes (dense blocks), whichever faer
//!   finds cheaper for the pattern; a large one shares its supernodes among
//!   the machine's cores (`supernodes.rs`, mitcad#7082), and so do the solves
//!   with its factor (mitcad#7084). Factorised once, it solves every load
//!   case of a study. It does not pivot: the stiffness is
//!   positive definite, and a shifted matrix of an eigen analysis keeps the
//!   pivots' signs that the Sturm sequence check counts.
//! - **Iterative:** conjugate gradients preconditioned by one V-cycle of
//!   our own smoothed aggregation algebraic multigrid ([`crate::amg`],
//!   mitcad#3283; it replaced the diagonal preconditioner), with the
//!   rigid-body motions as its near-null space when the analysis gives
//!   them. Little memory, and its iterations hardly grow with the mesh.
//!   Its products and preconditioner run on a compute backend
//!   ([`crate::compute`], mitcad#3282): the CPU, or for a large system the
//!   GPU in mixed precision, to the same tolerance.
//!
//! The iterative solver checks the cancel flag in every iteration; the
//! direct one before and after its factorisation and each solve, and a
//! factorisation on several cores between its supernodes (faer's own, of a
//! smaller matrix, runs to its end once started).

use std::sync::Arc;
use std::time::Instant;

use faer::dyn_stack::{MemBuffer, MemStack, StackReq};
use faer::linalg::cholesky::ldlt::factor::{LdltError, LdltRegularization};
use faer::perm::PermRef;
use faer::sparse::linalg::amd;
use faer::sparse::linalg::cholesky::supernodal::{SupernodalLdltRef, SymbolicSupernodalCholesky};
use faer::sparse::linalg::cholesky::{
    CholeskySymbolicParams, LdltRef, SymbolicCholesky, SymbolicCholeskyRaw, SymmetricOrdering,
    factorize_symbolic_cholesky,
};
use faer::sparse::{SparseColMatRef, SymbolicSparseColMatRef};
use faer::{Conj, MatMut, Par, Side, Spec};

use crate::amg::{Amg, NearNullSpace};
use crate::compute::{self, ComputeChoice, Footprint, InnerSolver, Precision, Rough};
use crate::control::{Control, Stage};
use crate::error::FeaError;
use crate::sparse::CsrMatrix;
use crate::supernodes::Sharing;
use crate::system_note::SystemNote;
use crate::{memory, parallel};

/// The multiplications from which a factorisation by supernodes is shared
/// among the cores (mitcad#7082): some tenths of a second on one. It depends
/// on the matrix alone, so a model's results do not change with the
/// computer's cores.
const SHARED_WORK: f64 = 1e9;

/// Which solver to use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SolverChoice {
    /// Direct when its factor fits in [`DIRECT_PREFERRED`] and
    /// [`SolverSettings::memory_limit`], iterative otherwise
    /// ([`method_for`]).
    #[default]
    Auto,
    /// Always the direct solver.
    Direct,
    /// Always the iterative solver.
    Iterative,
}

/// The largest direct factor the automatic choice takes while the iterative
/// solver fits in the memory allowed, so that the method of a model does not
/// change with the memory of a computer that allows this much (4 GiB free).
///
/// It was 1 GiB until mitcad#8150: on a thin tube of 271 221 unknowns such a
/// factor was made and solved with in some 1 s, and with 374 250 unknowns,
/// whose factor is larger, the iterative solver took 51 s. A thin body's factor is
/// small for its unknowns, and its conjugate gradients converge slowly.
pub const DIRECT_PREFERRED: u64 = 2 << 30;

/// The solver's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolverSettings {
    /// Which solver.
    pub choice: SolverChoice,
    /// The iterative solver's relative residual tolerance.
    pub tolerance: f64,
    /// The iterative solver's iteration limit (`None`: ten times the
    /// degrees of freedom, at least 1000).
    pub max_iterations: Option<usize>,
    /// The memory the solver may use, in bytes. The caller passes what
    /// fits comfortably in the free memory (a study's solve does); the
    /// default is 1 GiB.
    pub memory_limit: u64,
    /// Where the iterative solver computes (mitcad#3282): the GPU for a
    /// large system when one is there and allowed, else the CPU.
    pub compute: ComputeChoice,
}

impl Default for SolverSettings {
    fn default() -> Self {
        Self {
            choice: SolverChoice::Auto,
            tolerance: 1e-10,
            max_iterations: None,
            memory_limit: 1 << 30,
            compute: ComputeChoice::Auto,
        }
    }
}

/// The method a solve used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// The sparse LDLᵀ factorisation.
    Direct,
    /// Conjugate gradients with the algebraic multigrid preconditioner.
    Iterative,
}

/// How exactly the iterative solver solves one right-hand side: to the
/// relative residual `tolerance`, or before it to a solution as `rough` as
/// that, where its backend can tell one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Aim {
    pub(crate) tolerance: f64,
    pub(crate) rough: Rough,
}

impl Aim {
    /// To the relative residual `tolerance`.
    pub(crate) fn to(tolerance: f64) -> Self {
        Self {
            tolerance,
            rough: Rough::default(),
        }
    }
}

/// A system ready to solve right-hand sides.
pub enum Prepared {
    /// Factorised.
    Direct(SparseLdlt),
    /// The matrix and its preconditioner.
    Iterative(Box<AmgPcg>),
}

impl Prepared {
    /// The method.
    pub fn method(&self) -> Method {
        match self {
            Prepared::Direct(_) => Method::Direct,
            Prepared::Iterative(_) => Method::Iterative,
        }
    }

    /// The device its solves run on (mitcad#3282): `CPU`, or the GPU's
    /// name.
    pub fn device(&self) -> &str {
        match self {
            Prepared::Direct(_) => "CPU",
            Prepared::Iterative(pcg) => pcg.device(),
        }
    }

    /// The GPU whose memory did not hold the system, so that the CPU solves
    /// it in its place (mitcad#7295); none otherwise.
    pub fn gpu_full(&self) -> Option<String> {
        match self {
            Prepared::Direct(_) => None,
            Prepared::Iterative(pcg) => pcg.gpu_full().map(str::to_owned),
        }
    }

    /// The bytes the solver holds.
    pub fn memory(&self) -> u64 {
        match self {
            Prepared::Direct(ldlt) => ldlt.memory(),
            Prepared::Iterative(pcg) => (pcg.amg.matrix().rows as u64) * 8 * 9 + pcg.amg.memory(),
        }
    }

    /// Solves `A x = b`; also returns the iterations (0 for the direct
    /// solver).
    pub fn solve(&self, b: &[f64], control: &Control) -> Result<(Vec<f64>, usize), FeaError> {
        match self {
            Prepared::Direct(ldlt) => Ok((ldlt.solve(b, control)?, 0)),
            Prepared::Iterative(pcg) => pcg.solve(b, control),
        }
    }

    /// [`Self::solve`], the iterative solver only as exactly as `aim` says
    /// instead of its settings (mitcad#7338).
    pub(crate) fn solve_to(
        &self,
        b: &[f64],
        aim: Aim,
        control: &Control,
    ) -> Result<(Vec<f64>, usize), FeaError> {
        match self {
            Prepared::Direct(_) => self.solve(b, control),
            Prepared::Iterative(pcg) => pcg.solve_roughly(b, aim, control),
        }
    }
}

fn iterative_memory(a: &CsrMatrix) -> u64 {
    // For each of the matrix' stored entries: the matrix, which is the
    // multigrid hierarchy's finest level (a value and a column, 12 bytes),
    // the coarse matrices and the prolongators both ways (about one and a
    // half times it for elasticity, 16 to 20) and the smoothers' copies (6
    // to 8); and nine vectors (mitcad#6544). The hierarchy's set-up holds a
    // product (`A P`) for a while instead of the smoothers, once since
    // mitcad#7364, which this does not count. Nor does it count a GPU's copy
    // in the computer's memory: `compute::Footprint` does, when the
    // hierarchy's size is known.
    (a.nnz() as u64) * 40 + (a.n as u64) * 8 * 9
}

/// The same of a matrix that is not there yet, by its stored entries and
/// its unknowns (mitcad#6149, [`crate::memory_estimate`]).
pub(crate) fn iterative_bytes(entries: f64, unknowns: f64) -> f64 {
    entries * 40.0 + unknowns * 72.0
}

/// Refuses a system neither solver can fit in the memory `settings` allow,
/// by its size alone, before its matrix is made (mitcad#7364): a mesh several
/// times too large took more memory to assemble than the refusal guards. The
/// direct solver needs the triangle it is handed (four words for each entry)
/// and a factor of at least as many entries, whatever the ordering.
pub(crate) fn check_size(
    unknowns: usize,
    entries: usize,
    settings: &SolverSettings,
) -> Result<(), FeaError> {
    let iterative = iterative_bytes(entries as f64, unknowns as f64) as u64;
    let direct = entries as u64 / 2 * 32;
    let (least, needed) = match settings.choice {
        SolverChoice::Direct => (direct, direct),
        SolverChoice::Iterative => (iterative, iterative),
        SolverChoice::Auto => (direct.min(iterative), iterative),
    };
    if least > settings.memory_limit {
        return Err(FeaError::TooLarge {
            dofs: unknowns,
            needed,
            limit: settings.memory_limit,
        });
    }
    Ok(())
}

/// The method that solves a model whose direct factor needs `direct` bytes
/// and whose iterative solver needs `iterative`, with `limit` allowed; none
/// when the model does not fit.
pub fn method_for(choice: SolverChoice, direct: u64, iterative: u64, limit: u64) -> Option<Method> {
    match choice {
        SolverChoice::Direct => (direct <= limit).then_some(Method::Direct),
        SolverChoice::Iterative => (iterative <= limit).then_some(Method::Iterative),
        SolverChoice::Auto if direct <= limit.min(DIRECT_PREFERRED) => Some(Method::Direct),
        SolverChoice::Auto if iterative <= limit => Some(Method::Iterative),
        SolverChoice::Auto => (direct <= limit).then_some(Method::Direct),
    }
}

/// Chooses a solver for `a` by `settings` and prepares it. `name` turns an
/// equation number into the (node, component) a zero pivot is reported at.
pub fn prepare(
    a: CsrMatrix,
    settings: &SolverSettings,
    control: &Control,
    name: &dyn Fn(usize) -> (usize, usize),
) -> Result<Prepared, FeaError> {
    prepare_with(a, settings, control, name, None)
}

/// [`prepare`] with the near-null space the iterative solver's multigrid
/// builds on (the rigid-body motions of an elastic body's nodes; none: the
/// constant vector).
///
/// The choice compares the direct factor's size, which the symbolic
/// analysis gives exactly before the factorisation, and the iterative
/// solver's with the memory allowed; a model neither fits in is refused.
pub fn prepare_with(
    a: CsrMatrix,
    settings: &SolverSettings,
    control: &Control,
    name: &dyn Fn(usize) -> (usize, usize),
    near: Option<&NearNullSpace>,
) -> Result<Prepared, FeaError> {
    let plan = Plan::of(&a, settings, control)?;
    control.note(SystemNote::Method {
        method: match plan {
            Plan::Direct(_) => Method::Direct,
            Plan::Iterative => Method::Iterative,
        },
        unknowns: a.n,
        entries: a.nnz(),
        needed: match &plan {
            Plan::Direct(symbolic) => symbolic.factor_memory(),
            Plan::Iterative => iterative_memory(&a),
        },
        allowed: settings.memory_limit,
    });
    prepare_planned(a, &plan, settings, control, name, near)
}

/// How the matrices of one pattern are solved: the method chosen and, for
/// the direct solver, their symbolic analysis. An analysis that solves the
/// same pattern again and again (Newton's iterations, mitcad#7009) chooses
/// once; nothing in it depends on the matrix' values.
pub(crate) enum Plan {
    /// Factorised, by this analysis.
    Direct(Arc<SymbolicLdlt>),
    /// Conjugate gradients.
    Iterative,
}

impl Plan {
    /// The plan for matrices of `a`'s pattern by `settings`; refused when
    /// neither solver fits in the memory allowed.
    pub(crate) fn of(
        a: &CsrMatrix,
        settings: &SolverSettings,
        control: &Control,
    ) -> Result<Self, FeaError> {
        let iterative_bytes = iterative_memory(a);
        let limit = settings.memory_limit;
        let too_large = |needed| FeaError::TooLarge {
            dofs: a.n,
            needed,
            limit,
        };
        // The symbolic analysis (the ordering and the factor's pattern) needs
        // memory of the matrix' size only, so it is run whenever the direct
        // solver may be chosen.
        match settings.choice {
            SolverChoice::Iterative if iterative_bytes > limit => Err(too_large(iterative_bytes)),
            SolverChoice::Iterative => Ok(Plan::Iterative),
            SolverChoice::Direct | SolverChoice::Auto => {
                control.check()?;
                let symbolic = SymbolicLdlt::analyse(a)?;
                let direct_bytes = symbolic.factor_memory();
                match method_for(settings.choice, direct_bytes, iterative_bytes, limit) {
                    Some(Method::Direct) => Ok(Plan::Direct(Arc::new(symbolic))),
                    Some(Method::Iterative) => Ok(Plan::Iterative),
                    None if settings.choice == SolverChoice::Auto => {
                        Err(too_large(direct_bytes.min(iterative_bytes)))
                    }
                    None => Err(too_large(direct_bytes)),
                }
            }
        }
    }
}

/// [`prepare_with`] by the `plan` of the matrix' pattern.
pub(crate) fn prepare_planned(
    a: CsrMatrix,
    plan: &Plan,
    settings: &SolverSettings,
    control: &Control,
    name: &dyn Fn(usize) -> (usize, usize),
    near: Option<&NearNullSpace>,
) -> Result<Prepared, FeaError> {
    control.report(Stage::Factorisation, 0.0);
    let prepared = match plan {
        Plan::Direct(symbolic) => {
            Prepared::Direct(SparseLdlt::factor(&a, Arc::clone(symbolic), control, name)?)
        }
        Plan::Iterative => {
            let scalar;
            let near = match near {
                Some(near) => near,
                None => {
                    scalar = NearNullSpace::scalar(a.n);
                    &scalar
                }
            };
            Prepared::Iterative(Box::new(AmgPcg::new(a, near, settings, control)?))
        }
    };
    control.report(Stage::Factorisation, 1.0);
    Ok(prepared)
}

/// The symbolic analysis of `a` when [`prepare_with`] would factorise it:
/// none when the settings, the factor's size or the memory allowed take the
/// iterative solver, or refuse the model.
pub(crate) fn analyse_direct(
    a: &CsrMatrix,
    settings: &SolverSettings,
    control: &Control,
) -> Result<Option<SymbolicLdlt>, FeaError> {
    if settings.choice == SolverChoice::Iterative {
        return Ok(None);
    }
    control.check()?;
    let symbolic = SymbolicLdlt::analyse(a)?;
    let method = method_for(
        settings.choice,
        symbolic.factor_memory(),
        iterative_memory(a),
        settings.memory_limit,
    );
    Ok((method == Some(Method::Direct)).then_some(symbolic))
}

/// The symbolic analysis of a symmetric matrix' sparse LDLᵀ factorisation
/// (faer's): the fill-reducing ordering (approximate minimum degree) and
/// the pattern of the factor, so that the factor's size is known before it
/// is computed. Every matrix of the analysed pattern reuses it (the
/// shifted matrices of an eigen analysis).
pub struct SymbolicLdlt {
    n: usize,
    /// The analysed matrix' stored entries (both triangles).
    nnz: usize,
    /// The lower triangle by columns (the upper one by rows of the
    /// symmetric matrix): where each column starts, the rows, and where
    /// each entry is in the matrix' values.
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    source: Vec<usize>,
    /// `order[new]` is the old equation number.
    order: Vec<usize>,
    symbolic: SymbolicCholesky<usize>,
    /// The workspaces of the numeric factorisation and of a solve.
    factor_scratch: StackReq,
    solve_scratch: StackReq,
    /// How a large factorisation is shared among the cores.
    sharing: Option<Sharing>,
}

impl SymbolicLdlt {
    /// Analyses the pattern of `a` (its values are not read).
    pub fn analyse(a: &CsrMatrix) -> Result<Self, FeaError> {
        Self::analyse_shared_from(a, SHARED_WORK)
    }

    /// [`Self::analyse`], the factorisation shared among the cores from
    /// `least` multiplications on.
    fn analyse_shared_from(a: &CsrMatrix, least: f64) -> Result<Self, FeaError> {
        let n = a.n;
        let mut col_ptr = Vec::with_capacity(n + 1);
        let mut row_idx = memory::with_room(a.nnz() / 2 + n)?;
        let mut source = memory::with_room(a.nnz() / 2 + n)?;
        col_ptr.push(0);
        for row in 0..n {
            for entry in a.row_start[row]..a.row_start[row + 1] {
                if a.cols[entry] >= row {
                    row_idx.push(a.cols[entry]);
                    source.push(entry);
                }
            }
            col_ptr.push(row_idx.len());
        }
        let pattern = SymbolicSparseColMatRef::new_checked(n, n, &col_ptr, None, &row_idx);
        let by_blocks = order_by_blocks(a)?;
        let symbolic = factorize_symbolic_cholesky(
            pattern,
            Side::Lower,
            match &by_blocks {
                Some((order, place)) => {
                    let order =
                        PermRef::<usize, usize>::new_checked(order.as_slice(), place.as_slice(), n);
                    SymmetricOrdering::Custom(order)
                }
                None => SymmetricOrdering::Amd,
            },
            CholeskySymbolicParams::default(),
        )
        .map_err(|_| no_memory())?;
        let order = match symbolic.perm() {
            Some(perm) => perm.arrays().0.to_vec(),
            None => (0..n).collect(),
        };
        let factor_scratch =
            symbolic.factorize_numeric_ldlt_scratch::<f64>(Par::Seq, Spec::default());
        let solve_scratch = symbolic.solve_in_place_scratch::<f64>(1, Par::Seq);
        let mut analysed = Self {
            n,
            nnz: a.nnz(),
            col_ptr,
            row_idx,
            source,
            order,
            symbolic,
            factor_scratch,
            solve_scratch,
            sharing: None,
        };
        if let SymbolicCholeskyRaw::Supernodal(raw) = analysed.symbolic.raw()
            && analysed.factor_work() >= least
        {
            analysed.sharing =
                Sharing::of(raw, &analysed.col_ptr, &analysed.row_idx, &analysed.order);
        }
        Ok(analysed)
    }

    /// Whether `a` has the analysed pattern's size (the callers factorise
    /// matrices of the analysed pattern only).
    pub fn fits(&self, a: &CsrMatrix) -> bool {
        a.n == self.n && a.nnz() == self.nnz
    }

    /// The entries of the factor L, its diagonal (D) included.
    pub fn factor_entries(&self) -> usize {
        self.symbolic.len_val()
    }

    /// The multiplications (each with its addition) of a numeric
    /// factorisation, about: the sum of the squares of the factor's column
    /// lengths.
    pub(crate) fn factor_work(&self) -> f64 {
        let square = |length: usize| (length as f64).powi(2);
        match self.symbolic.raw() {
            SymbolicCholeskyRaw::Simplicial(raw) => raw
                .col_ptr()
                .windows(2)
                .map(|column| square(column[1] - column[0]))
                .sum(),
            // A supernode's columns: its dense block's triangle and the
            // rows below it.
            SymbolicCholeskyRaw::Supernodal(raw) => (0..raw.n_supernodes())
                .map(|index| {
                    let columns = raw.supernode_end()[index] - raw.supernode_begin()[index];
                    let below = raw.supernode(index).pattern().len();
                    (1..=columns).map(|k| square(below + k)).sum::<f64>()
                })
                .sum(),
        }
    }

    /// The bytes the direct solver needs: the factor's values, its
    /// structure (row indices, the supernodes, the ordering), the lower
    /// triangle handed to the factorisation, and the workspaces of the
    /// factorisation and of a solve. A shared factorisation keeps the
    /// entries' places instead of that triangle, and its panels take about
    /// what the permuted copy in the workspace counted here does; its solves
    /// have places and vectors of their own.
    pub fn factor_memory(&self) -> u64 {
        let words = |count: usize| count as u64 * 8;
        let structure = match self.symbolic.raw() {
            SymbolicCholeskyRaw::Simplicial(raw) => raw.col_ptr().len() + raw.row_idx().len(),
            // The row indices by columns and by rows, five arrays per
            // supernode.
            SymbolicCholeskyRaw::Supernodal(raw) => {
                2 * raw.row_idx().len() + 5 * (raw.n_supernodes() + 1) + self.n
            }
        };
        words(self.factor_entries())
            + words(structure + 2 * self.n)
            + words(self.col_ptr.len() + 3 * self.row_idx.len())
            + words(self.order.len() + self.n)
            + self.factor_scratch.size_bytes() as u64
            + self.solve_scratch.size_bytes() as u64
            + self.sharing.as_ref().map_or(0, Sharing::solve_memory)
    }

    /// The pivots (D) of a factor's values, in elimination order.
    fn pivots(&self, values: &[f64]) -> Vec<f64> {
        match self.symbolic.raw() {
            // The diagonal is each column's first entry.
            SymbolicCholeskyRaw::Simplicial(raw) => raw.col_ptr()[..self.n]
                .iter()
                .map(|&start| values[start])
                .collect(),
            // The diagonal of each supernode's dense block.
            SymbolicCholeskyRaw::Supernodal(raw) => {
                let factor = SupernodalLdltRef::new(raw, values);
                let mut pivots = vec![0.0; self.n];
                for index in 0..raw.n_supernodes() {
                    let node = factor.supernode(index);
                    let block = node.val();
                    for k in 0..block.ncols() {
                        pivots[node.start() + k] = block[(k, k)];
                    }
                }
                pivots
            }
        }
    }
}

/// The first row of each block of `a`, then its rows: neighbouring rows of
/// one pattern that are coupled to each other (a node's displacement
/// components) are one block.
fn pattern_blocks(a: &CsrMatrix) -> Vec<usize> {
    let mut start = vec![0];
    for row in 1..a.n {
        let (above, cols) = (a.row_cols(row - 1), a.row_cols(row));
        let one = above.len() == cols.len()
            && cols.binary_search(&(row - 1)).is_ok()
            && cols.binary_search(&row).is_ok()
            && above == cols;
        if !one {
            start.push(row);
        }
    }
    if a.n > 0 {
        start.push(a.n);
    }
    start
}

/// An ordering of a matrix' rows: the old row at each new place, and the new
/// place of each old row.
type RowOrder = (Vec<usize>, Vec<usize>);

/// The approximate minimum degree ordering of the blocks of `a`
/// ([`pattern_blocks`]), each block's rows one after another
/// (`order[new]` is the old row, `place[old]` the new one); none when every
/// row is a block of its own, which the library orders as it is.
///
/// Rows of one pattern are eliminated together by the ordering anyway; told
/// so beforehand, it reads a graph of a node for every three unknowns and
/// one entry for nine, where reading the whole matrix took a large study's
/// solve longer than its iterations (mitcad#6544).
fn order_by_blocks(a: &CsrMatrix) -> Result<Option<RowOrder>, FeaError> {
    let start = pattern_blocks(a);
    let blocks = start.len() - 1;
    if blocks == a.n || blocks == 0 {
        return Ok(None);
    }
    let mut block_of = vec![0usize; a.n];
    for block in 0..blocks {
        block_of[start[block]..start[block + 1]].fill(block);
    }
    // The lower triangle by columns, as the matrix' own: a block couples
    // with all of another or with none of it, so its first row says which.
    let mut col_ptr = Vec::with_capacity(blocks + 1);
    let mut row_idx = Vec::new();
    col_ptr.push(0);
    for block in 0..blocks {
        for &col in a.row_cols(start[block]) {
            let other = block_of[col];
            if other >= block && start[other] == col {
                row_idx.push(other);
            }
        }
        col_ptr.push(row_idx.len());
    }
    let (mut order, mut place) = (vec![0usize; blocks], vec![0usize; blocks]);
    let mut workspace = MemBuffer::try_new(amd::order_maybe_unsorted_scratch::<usize>(
        blocks,
        row_idx.len(),
    ))
    .map_err(|_| no_memory())?;
    amd::order_maybe_unsorted(
        &mut order,
        &mut place,
        SymbolicSparseColMatRef::new_checked(blocks, blocks, &col_ptr, None, &row_idx),
        amd::Control::default(),
        MemStack::new(&mut workspace),
    )
    .map_err(|_| no_memory())?;
    let rows: Vec<usize> = order
        .iter()
        .flat_map(|&block| start[block]..start[block + 1])
        .collect();
    let mut places = vec![0usize; a.n];
    for (new, &old) in rows.iter().enumerate() {
        places[old] = new;
    }
    Ok(Some((rows, places)))
}

fn no_memory() -> FeaError {
    FeaError::Setup(
        "the model is too large for the direct solver: its memory could not be allocated"
            .to_string(),
    )
}

/// The sparse LDLᵀ factor of a symmetric matrix (faer's, after its
/// symbolic analysis [`SymbolicLdlt`]).
pub struct SparseLdlt {
    symbolic: Arc<SymbolicLdlt>,
    values: Vec<f64>,
}

impl SparseLdlt {
    /// Factorises the positive definite `a`, of the pattern `symbolic`
    /// analysed. A pivot that is not positive is refused as singular.
    pub fn factor(
        a: &CsrMatrix,
        symbolic: Arc<SymbolicLdlt>,
        control: &Control,
        name: &dyn Fn(usize) -> (usize, usize),
    ) -> Result<Self, FeaError> {
        Self::factor_signed(a, symbolic, control, name, false).map(|(ldlt, _)| ldlt)
    }

    /// Factorises a symmetric matrix that may be indefinite (a shifted
    /// stiffness `K − σ M` of an eigenvalue analysis, mitcad#1335 section
    /// 8), without pivoting; also returns how many pivots are negative,
    /// which by Sylvester's law of inertia is how many eigenvalues of the
    /// pencil lie below the shift (the Sturm sequence check, Bathe,
    /// "Finite Element Procedures", section 11.4.3; the count does not
    /// depend on the ordering). A pivot that is zero within rounding is
    /// refused as singular.
    pub fn factor_indefinite(
        a: &CsrMatrix,
        symbolic: Arc<SymbolicLdlt>,
        control: &Control,
        name: &dyn Fn(usize) -> (usize, usize),
    ) -> Result<(Self, usize), FeaError> {
        Self::factor_signed(a, symbolic, control, name, true)
    }

    fn factor_signed(
        a: &CsrMatrix,
        symbolic: Arc<SymbolicLdlt>,
        control: &Control,
        name: &dyn Fn(usize) -> (usize, usize),
        indefinite: bool,
    ) -> Result<(Self, usize), FeaError> {
        assert!(
            symbolic.fits(a),
            "a sparse factorisation of a matrix of another pattern than the analysed one"
        );
        control.check()?;
        let since = Instant::now();
        let n = symbolic.n;
        let mut values = memory::zeros(symbolic.factor_entries())?;
        let failed = if let (Some(sharing), SymbolicCholeskyRaw::Supernodal(raw)) =
            (&symbolic.sharing, symbolic.symbolic.raw())
        {
            let stop = control.cancel_flag();
            parallel::in_pool_of(sharing.threads(), || {
                sharing.factor(raw, &symbolic.source, &a.vals, &mut values, stop)
            })
        } else {
            let mut lower: Vec<f64> = memory::with_room(symbolic.source.len())?;
            lower.extend(symbolic.source.iter().map(|&entry| a.vals[entry]));
            let mut workspace =
                MemBuffer::try_new(symbolic.factor_scratch).map_err(|_| no_memory())?;
            let matrix = SparseColMatRef::new(
                SymbolicSparseColMatRef::new_checked(
                    n,
                    n,
                    &symbolic.col_ptr,
                    None,
                    &symbolic.row_idx,
                ),
                &lower,
            );
            // No regularisation: a pivot that is zero or not finite stops
            // the factorisation there.
            match symbolic.symbolic.factorize_numeric_ldlt(
                &mut values,
                matrix,
                Side::Lower,
                LdltRegularization::default(),
                Par::Seq,
                MemStack::new(&mut workspace),
                Spec::default(),
            ) {
                Ok(_) => None,
                Err(LdltError::ZeroPivot { index }) => Some(index),
            }
        };
        if let Some(times) = control.direct_times() {
            times.factorised(since.elapsed());
        }
        control.check()?;
        // The pivots before the one the factorisation stopped at are
        // final; the first that is zero within rounding (relative to the
        // matrix' own diagonal entry) names the singular equation.
        let singular = |new: usize| {
            let (node, component) = name(symbolic.order[new]);
            FeaError::Singular { node, component }
        };
        let pivots = symbolic.pivots(&values);
        let mut negative = 0;
        for (new, &pivot) in pivots.iter().enumerate().take(failed.unwrap_or(n)) {
            let old = symbolic.order[new];
            let diagonal = a.get(old, old);
            let usable = if indefinite {
                pivot.is_finite() && pivot.abs() > 1e-14 * diagonal.abs()
            } else {
                pivot.is_finite() && pivot > 1e-14 * diagonal.abs()
            };
            if !usable {
                return Err(singular(new));
            }
            if pivot < 0.0 {
                negative += 1;
            }
        }
        if let Some(index) = failed {
            return Err(singular(index));
        }
        Ok((Self { symbolic, values }, negative))
    }

    /// The bytes the factor and its solves hold.
    pub fn memory(&self) -> u64 {
        self.symbolic.factor_memory()
    }

    /// Solves `A x = b`.
    pub fn solve(&self, b: &[f64], control: &Control) -> Result<Vec<f64>, FeaError> {
        let mut x = b.to_vec();
        self.solve_columns(&mut x, 1, control)?;
        Ok(x)
    }

    /// Solves `A X = B` in place for `columns` right-hand sides, one after
    /// another in `x`: together they cost much less than one by one.
    pub(crate) fn solve_columns(
        &self,
        x: &mut [f64],
        columns: usize,
        control: &Control,
    ) -> Result<(), FeaError> {
        control.check()?;
        let since = Instant::now();
        let symbolic = &self.symbolic;
        if let (Some(sharing), SymbolicCholeskyRaw::Supernodal(raw)) =
            (&symbolic.sharing, symbolic.symbolic.raw())
        {
            let threads = sharing.solve_threads(raw, columns);
            self.solve_shared(sharing, raw, threads, x, columns);
        } else {
            self.solve_alone(x, columns)?;
        }
        if let Some(times) = control.direct_times() {
            times.solved(columns, since.elapsed());
        }
        control.check()
    }

    /// [`Self::solve_columns`] by the library, on the calling thread.
    fn solve_alone(&self, x: &mut [f64], columns: usize) -> Result<(), FeaError> {
        let symbolic = &self.symbolic;
        let scratch = if columns == 1 {
            symbolic.solve_scratch
        } else {
            symbolic
                .symbolic
                .solve_in_place_scratch::<f64>(columns, Par::Seq)
        };
        let mut workspace = MemBuffer::try_new(scratch).map_err(|_| no_memory())?;
        LdltRef::new(&symbolic.symbolic, &self.values).solve_in_place_with_conj(
            Conj::No,
            MatMut::from_column_major_slice_mut(x, symbolic.n, columns),
            Par::Seq,
            MemStack::new(&mut workspace),
        );
        Ok(())
    }

    /// [`Self::solve_columns`] shared among so many threads.
    fn solve_shared(
        &self,
        sharing: &Sharing,
        raw: &SymbolicSupernodalCholesky<usize>,
        threads: usize,
        x: &mut [f64],
        columns: usize,
    ) {
        let (n, order) = (self.symbolic.n, &self.symbolic.order);
        let mut ordered = Vec::with_capacity(x.len());
        for column in x.chunks_exact(n) {
            ordered.extend(order.iter().map(|&old| column[old]));
        }
        parallel::in_pool_of(threads, || {
            sharing.solve(raw, &self.values, &mut ordered, columns);
        });
        for (column, solved) in x.chunks_exact_mut(n).zip(ordered.chunks_exact(n)) {
            for (&old, value) in order.iter().zip(solved) {
                column[old] = *value;
            }
        }
    }
}

/// Conjugate gradients preconditioned by an algebraic multigrid V-cycle,
/// on the compute backend chosen for the system (mitcad#3282): on the CPU
/// in f64, or on the GPU in f32 inside the CPU's outer method in f64
/// ([`crate::compute`]).
pub struct AmgPcg {
    /// The hierarchy, whose finest level is the system's matrix.
    amg: Arc<Amg>,
    inner: Box<dyn InnerSolver>,
    precision: Precision,
    device: String,
    gpu_full: Option<String>,
    tolerance: f64,
    max_iterations: usize,
}

impl AmgPcg {
    /// Prepares the solver for `a`: builds the multigrid hierarchy and
    /// hands it to the backend `settings.compute` and the control's
    /// preference choose.
    pub fn new(
        a: CsrMatrix,
        near: &NearNullSpace,
        settings: &SolverSettings,
        control: &Control,
    ) -> Result<Self, FeaError> {
        let n = a.n;
        let amg = Arc::new(Amg::new(a, near, control)?);
        let max_iterations = settings.max_iterations.unwrap_or((10 * n).max(1000));
        let footprint = Footprint {
            held: amg.memory(),
            copied: amg.copied_memory(),
            allowed: settings.memory_limit,
        };
        let chosen = compute::prepare(n, settings.compute, footprint, control, |backend| {
            backend.sparse(&amg, control)
        })?;
        Ok(Self {
            amg,
            inner: chosen.inner,
            precision: chosen.precision,
            device: chosen.device,
            gpu_full: chosen.gpu_full,
            tolerance: settings.tolerance,
            max_iterations,
        })
    }

    /// The multigrid's levels.
    pub fn levels(&self) -> usize {
        self.amg.depth()
    }

    /// The device that iterates: `CPU`, or the GPU's name.
    pub fn device(&self) -> &str {
        &self.device
    }

    /// The GPU whose memory did not hold the system, so that the CPU
    /// iterates in its place; none otherwise.
    pub fn gpu_full(&self) -> Option<&str> {
        self.gpu_full.as_deref()
    }

    /// The precision of its iterations.
    pub fn precision(&self) -> Precision {
        self.precision
    }

    /// Solves `A x = b` to the relative residual tolerance.
    pub fn solve(&self, b: &[f64], control: &Control) -> Result<(Vec<f64>, usize), FeaError> {
        self.solve_from(b, None, control)
    }

    /// Solves `A x = b` from a first guess (a warm start: the previous
    /// solution of a sequence of solves).
    pub fn solve_from(
        &self,
        b: &[f64],
        start: Option<&[f64]>,
        control: &Control,
    ) -> Result<(Vec<f64>, usize), FeaError> {
        self.solve_to(b, start, self.tolerance, control)
    }

    /// Solves `A x = b` as exactly as `aim` says. The GPU's inner solves are
    /// steps of an outer method, which goes on to the tolerance.
    fn solve_roughly(
        &self,
        b: &[f64],
        aim: Aim,
        control: &Control,
    ) -> Result<(Vec<f64>, usize), FeaError> {
        if aim.rough == Rough::default() || self.precision == Precision::Single {
            return self.solve_to(b, None, aim.tolerance, control);
        }
        let most = self.max_iterations;
        let solved = self
            .inner
            .solve_roughly(b, aim.tolerance, aim.rough, most, control)?;
        if !solved.reached {
            return Err(FeaError::NotConverged {
                iterations: solved.iterations,
                residual: solved.residual,
            });
        }
        Ok((solved.x, solved.iterations))
    }

    /// [`Self::solve_from`] to the relative residual `tolerance`.
    fn solve_to(
        &self,
        b: &[f64],
        start: Option<&[f64]>,
        tolerance: f64,
        control: &Control,
    ) -> Result<(Vec<f64>, usize), FeaError> {
        let a = self.amg.matrix();
        compute::solve(
            &|x, y| a.mul(x, y),
            b,
            start,
            self.inner.as_ref(),
            self.precision,
            tolerance,
            self.max_iterations,
            control,
        )
    }
}

/// The Krylov vectors GMRES keeps before it restarts.
pub const GMRES_RESTART: usize = 30;

/// GMRES stops at this relative residual (of the right-hand side).
pub const GMRES_TOLERANCE: f64 = 1e-11;

/// Below this relative residual a restart that no longer halves the
/// residual has reached the solve's rounding: the system is solved.
const GMRES_ROUNDING: f64 = 1e-8;

/// The bytes [`solve_gmres`] needs for `n` unknowns: its Krylov vectors,
/// each with its preconditioned one, and its work vectors.
pub fn gmres_memory(n: usize) -> u64 {
    (2 * GMRES_RESTART + 4) as u64 * n as u64 * 8
}

/// Solves `A x = b` for a matrix that need not be symmetric (the contacts'
/// consistent tangent of sliding friction, mitcad#3722) by restarted
/// flexible GMRES (Saad, "Iterative Methods for Sparse Linear Systems",
/// 2nd edition, algorithm 9.6: the Arnoldi process with modified
/// Gram–Schmidt, the least-squares problem by Givens rotations),
/// preconditioned on the right by `preconditioner`, a prepared solver of a
/// matrix near `A` (its symmetric part, or the factor of an earlier
/// iteration's matrix). Flexible: each Krylov vector's preconditioned
/// vector is kept, so the preconditioner may be an inexact solve (the
/// iterative solver's conjugate gradients). The nearer the preconditioner,
/// the fewer the iterations: with the exact inverse of the symmetric part,
/// a handful.
///
/// Stops at the relative residual [`GMRES_TOLERANCE`], or below
/// `GMRES_ROUNDING` when a restart no longer halves it (the rounding of
/// the preconditioner's solves); after `max_iterations` without either,
/// [`FeaError::NotConverged`]. A preconditioned matrix that is singular
/// comes back as [`FeaError::Singular`] (without a node: a body nothing
/// holds). Also returns the iterations.
pub fn solve_gmres(
    a: &CsrMatrix,
    b: &[f64],
    preconditioner: &Prepared,
    max_iterations: usize,
    control: &Control,
) -> Result<(Vec<f64>, usize), FeaError> {
    let n = a.n;
    let norm = |v: &[f64]| dot(v, v).sqrt();
    let singular = || FeaError::Singular {
        node: 0,
        component: 0,
    };
    let mut x = vec![0.0; n];
    let b_norm = norm(b);
    if b_norm == 0.0 {
        return Ok((x, 0));
    }
    let mut r = b.to_vec();
    let mut product = vec![0.0; n];
    let mut previous = f64::INFINITY;
    let mut iterations = 0;
    loop {
        control.check()?;
        let beta = norm(&r);
        let residual = beta / b_norm;
        if !residual.is_finite() {
            return Err(singular());
        }
        if residual <= GMRES_TOLERANCE || (residual <= GMRES_ROUNDING && residual > 0.5 * previous)
        {
            return Ok((x, iterations));
        }
        if iterations >= max_iterations {
            return Err(FeaError::NotConverged {
                iterations,
                residual,
            });
        }
        previous = residual;
        // One cycle: the Arnoldi basis `v`, the preconditioned vectors `z`,
        // the Hessenberg matrix's columns rotated to upper triangular `h`,
        // the rotations and the rotated right-hand side `g`.
        let mut v: Vec<Vec<f64>> = vec![r.iter().map(|value| value / beta).collect()];
        let mut z: Vec<Vec<f64>> = Vec::with_capacity(GMRES_RESTART);
        let mut h: Vec<Vec<f64>> = Vec::with_capacity(GMRES_RESTART);
        let mut rotations: Vec<(f64, f64)> = Vec::with_capacity(GMRES_RESTART);
        let mut g = vec![beta];
        for j in 0..GMRES_RESTART {
            control.check()?;
            iterations += 1;
            let (zj, _) = preconditioner.solve(&v[j], control)?;
            a.mul(&zj, &mut product);
            z.push(zj);
            let mut w = product.clone();
            let mut column = Vec::with_capacity(j + 2);
            for basis in &v {
                let hij = dot(&w, basis);
                for (w, basis) in w.iter_mut().zip(basis) {
                    *w -= hij * basis;
                }
                column.push(hij);
            }
            let w_norm = norm(&w);
            column.push(w_norm);
            for (i, &(c, s)) in rotations.iter().enumerate() {
                let (upper, lower) = (column[i], column[i + 1]);
                column[i] = c * upper + s * lower;
                column[i + 1] = -s * upper + c * lower;
            }
            let (upper, lower) = (column[j], column[j + 1]);
            let length = upper.hypot(lower);
            let (c, s) = if length == 0.0 {
                (1.0, 0.0)
            } else {
                (upper / length, lower / length)
            };
            column[j] = length;
            column[j + 1] = 0.0;
            rotations.push((c, s));
            g.push(-s * g[j]);
            g[j] *= c;
            h.push(column);
            let estimate = g[j + 1].abs() / b_norm;
            // The new basis vector is zero: the solution is in the space
            // (or, with a zero diagonal, the matrix is singular).
            if w_norm == 0.0 || estimate <= GMRES_TOLERANCE || iterations >= max_iterations {
                break;
            }
            v.push(w.iter().map(|value| value / w_norm).collect());
        }
        // The least-squares solution `y` of the triangular system, and
        // `x += Z y`.
        let k = h.len();
        let mut y = vec![0.0; k];
        for i in (0..k).rev() {
            let mut sum = g[i];
            for l in i + 1..k {
                sum -= h[l][i] * y[l];
            }
            if h[i][i] == 0.0 {
                return Err(singular());
            }
            y[i] = sum / h[i][i];
        }
        for (coefficient, zl) in y.iter().zip(&z) {
            for (x, zl) in x.iter_mut().zip(zl) {
                *x += coefficient * zl;
            }
        }
        // The true residual, for the next cycle and the stop.
        a.mul(&x, &mut product);
        for ((r, b), ax) in r.iter_mut().zip(b).zip(&product) {
            *r = b - ax;
        }
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::DirectTimes;

    /// A `k` by `k` by `k` grid of nodes of three components, each coupled
    /// to itself and its six neighbours, the first node's first component
    /// held (it has two unknowns).
    fn elastic_grid(k: usize) -> CsrMatrix {
        let nodes = k * k * k;
        let first = |node: usize| (3 * node).saturating_sub(1);
        let components = |node: usize| first(node)..3 * node + 2;
        let mut rows = Vec::new();
        for node in 0..nodes {
            let (x, y, z) = (node % k, node / k % k, node / (k * k));
            let mut near = vec![node];
            for (at, step) in [(x, 1), (y, k), (z, k * k)] {
                if at > 0 {
                    near.push(node - step);
                }
                if at + 1 < k {
                    near.push(node + step);
                }
            }
            near.sort_unstable();
            let cols: Vec<usize> = near.into_iter().flat_map(components).collect();
            for _ in components(node) {
                rows.push(cols.clone());
            }
        }
        let mut a = CsrMatrix::from_pattern(rows);
        for row in 0..a.n {
            for entry in a.row_start[row]..a.row_start[row + 1] {
                let col = a.cols[entry];
                a.vals[entry] = if col == row { 30.0 } else { -1.0 };
            }
        }
        a
    }

    #[test]
    fn a_nodes_components_are_one_block() {
        let a = elastic_grid(3);
        assert_eq!(a.n, 80);
        let blocks = pattern_blocks(&a);
        assert_eq!(blocks.len(), 28);
        assert_eq!(blocks[..4], [0, 2, 5, 8]);
        assert_eq!(blocks[27], 80);
    }

    #[test]
    fn ordering_the_blocks_is_a_permutation_and_keeps_the_factor_small() {
        let a = elastic_grid(8);
        let (order, place) = order_by_blocks(&a).expect("ordered").expect("blocks");
        assert_eq!(order.len(), a.n);
        for (new, &old) in order.iter().enumerate() {
            assert_eq!(place[old], new);
        }
        // Against the ordering of every unknown on its own: the same rule on
        // the same graph, so about the same factor.
        let symbolic = SymbolicLdlt::analyse(&a).expect("analysed");
        let single = factorize_symbolic_cholesky(
            SymbolicSparseColMatRef::new_checked(
                a.n,
                a.n,
                &symbolic.col_ptr,
                None,
                &symbolic.row_idx,
            ),
            Side::Lower,
            SymmetricOrdering::Amd,
            CholeskySymbolicParams::default(),
        )
        .expect("analysed");
        let (blocks, single) = (symbolic.factor_entries() as f64, single.len_val() as f64);
        assert!(blocks < 1.5 * single, "{blocks} entries, {single} singly");
        // And the factor solves.
        let control = Control::none();
        let ldlt = SparseLdlt::factor(&a, Arc::new(symbolic), &control, &|k| (k, 0))
            .expect("positive definite");
        let wanted: Vec<f64> = (0..a.n).map(|k| (k as f64 * 0.3).sin()).collect();
        let mut b = vec![0.0; a.n];
        a.mul(&wanted, &mut b);
        let x = ldlt.solve(&b, &control).expect("solves");
        for (x, wanted) in x.iter().zip(&wanted) {
            assert!((x - wanted).abs() < 1e-10, "{x} for {wanted}");
        }
    }

    /// The factor's values of `a` by its shared factorisation on so many
    /// threads, and the pivot it failed at.
    fn shared(
        a: &CsrMatrix,
        symbolic: &SymbolicLdlt,
        threads: usize,
        control: &Control,
    ) -> (Vec<f64>, Option<usize>) {
        let (Some(sharing), SymbolicCholeskyRaw::Supernodal(raw)) =
            (&symbolic.sharing, symbolic.symbolic.raw())
        else {
            panic!("the factorisation is not shared");
        };
        let mut values = vec![0.0; symbolic.factor_entries()];
        let stop = control.cancel_flag();
        let failed = parallel::in_pool_of(threads, || {
            sharing.factor(raw, &symbolic.source, &a.vals, &mut values, stop)
        });
        (values, failed)
    }

    /// mitcad#7082: a factorisation shared among the cores gives the
    /// library's factor, the same to the bit on any number of threads.
    #[test]
    fn a_shared_factorisation_is_the_librarys_on_any_number_of_threads() {
        let mut a = elastic_grid(12);
        let alone = Arc::new(SymbolicLdlt::analyse_shared_from(&a, f64::INFINITY).expect("alone"));
        let among = Arc::new(SymbolicLdlt::analyse_shared_from(&a, 0.0).expect("shared"));
        assert!(alone.sharing.is_none());
        let (Some(sharing), SymbolicCholeskyRaw::Supernodal(raw)) =
            (&among.sharing, among.symbolic.raw())
        else {
            panic!("the factorisation is not shared");
        };
        // Branches side by side, and a supernode of several panels above.
        let (branches, widest) = sharing.shape(raw);
        assert!(
            branches > 1 && widest > 64,
            "{branches} branches, {widest} columns"
        );

        let control = Control::none();
        let name = |k: usize| (k, 0);
        let wanted: Vec<f64> = (0..a.n).map(|k| (k as f64 * 0.3).sin()).collect();
        // Every third unknown with a negative diagonal.
        let signed = |row: usize| if row.is_multiple_of(3) { -30.0 } else { 30.0 };
        type Diagonal<'a> = &'a dyn Fn(usize) -> f64;
        // Positive definite; shifted past its lowest eigenvalues; and
        // indefinite. The others of a row add up to 20 at most: with 30 on
        // the diagonal every pivot keeps its sign and its size in any order,
        // so the factor's values can be compared one by one. A shifted matrix
        // may have a pivot near zero, which magnifies the rounding of the
        // values after it (no pivoting): there the factor is judged by what
        // it solves.
        let cases: [(Diagonal<'_>, bool, Option<usize>); 3] = [
            (&|_| 30.0, true, Some(0)),
            (&|_| 15.0, false, None),
            (&signed, true, Some(a.n.div_ceil(3))),
        ];
        for (diagonal, by_value, known) in cases {
            for row in 0..a.n {
                let entry = a.row_start[row] + a.place(row, row);
                a.vals[entry] = diagonal(row);
            }
            let (library, negative) =
                SparseLdlt::factor_indefinite(&a, Arc::clone(&alone), &control, &name)
                    .expect("factorised alone");
            let (ours, ours_negative) =
                SparseLdlt::factor_indefinite(&a, Arc::clone(&among), &control, &name)
                    .expect("factorised shared");
            assert_eq!(negative, ours_negative);
            match known {
                Some(known) => assert_eq!(negative, known),
                None => assert!(negative > 0, "no negative pivot"),
            }
            if by_value {
                let largest = library.values.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                for (ours, library) in ours.values.iter().zip(&library.values) {
                    assert!(
                        (ours - library).abs() < 1e-11 * largest,
                        "{ours} for {library}"
                    );
                }
            }
            let mut b = vec![0.0; a.n];
            a.mul(&wanted, &mut b);
            let x = ours.solve(&b, &control).expect("solves");
            let mut left = vec![0.0; a.n];
            a.mul(&x, &mut left);
            for (left, b) in left.iter_mut().zip(&b) {
                *left -= b;
            }
            let share = (dot(&left, &left) / dot(&b, &b)).sqrt();
            let most = if by_value { 1e-12 } else { 1e-6 };
            assert!(share < most, "{share} of the right-hand side is left");
            for threads in [1, 2, 3, 8] {
                let (values, failed) = shared(&a, &among, threads, &control);
                assert_eq!(failed, None);
                assert!(values == ours.values, "other values on {threads} threads");
            }
        }

        // Unknowns nothing holds: the first in the order is named.
        for free in [100, 2000, 4000] {
            for row in 0..a.n {
                for entry in a.row_start[row]..a.row_start[row + 1] {
                    if row == free || a.cols[entry] == free {
                        a.vals[entry] = 0.0;
                    }
                }
            }
        }
        let refused = |symbolic: &Arc<SymbolicLdlt>| match SparseLdlt::factor_indefinite(
            &a,
            Arc::clone(symbolic),
            &control,
            &name,
        ) {
            Err(FeaError::Singular { node, .. }) => node,
            _ => panic!("a free unknown was not refused"),
        };
        let node = refused(&among);
        assert!([100, 2000, 4000].contains(&node), "unknown {node}");
        assert_eq!(node, refused(&alone));
        let (_, failed) = shared(&a, &among, 1, &control);
        for threads in [2, 8] {
            assert_eq!(shared(&a, &among, threads, &control).1, failed);
        }

        // Cancelled, it stops before the last supernode.
        let flag = std::sync::atomic::AtomicBool::new(true);
        let (values, failed) = shared(&a, &among, 2, &Control::none().with_cancel(&flag));
        assert_eq!(failed, None);
        let last = among.order[a.n - 1];
        assert_eq!(among.pivots(&values)[a.n - 1], a.get(last, last));
    }

    /// mitcad#7084: a solve shared among the cores gives the library's
    /// solution, the same to the bit on any number of threads, of one
    /// right-hand side and of several together.
    #[test]
    fn a_shared_solve_is_the_librarys_on_any_number_of_threads() {
        let mut a = elastic_grid(12);
        let symbolic = Arc::new(SymbolicLdlt::analyse_shared_from(&a, 0.0).expect("shared"));
        let (Some(sharing), SymbolicCholeskyRaw::Supernodal(raw)) =
            (&symbolic.sharing, symbolic.symbolic.raw())
        else {
            panic!("the factorisation is not shared");
        };
        let (branches, widest) = sharing.shape(raw);
        assert!(
            branches > 1 && widest > 64,
            "{branches} branches, {widest} columns"
        );
        let times = DirectTimes::default();
        let control = Control::none().with_direct_times(&times).quiet();
        // Positive definite, then with every third pivot negative. The others
        // of a row add up to 20 at most, so that no pivot is near zero, which
        // would magnify the two solves' rounding.
        for third in [30.0, -30.0] {
            for row in 0..a.n {
                let entry = a.row_start[row] + a.place(row, row);
                a.vals[entry] = if row.is_multiple_of(3) { third } else { 30.0 };
            }
            let (ldlt, negative) =
                SparseLdlt::factor_indefinite(&a, Arc::clone(&symbolic), &control, &|k| (k, 0))
                    .expect("factorised");
            assert_eq!(negative > 0, third < 0.0, "{negative} negative pivots");
            for sides in [1, 5] {
                let given: Vec<f64> = (0..a.n * sides).map(|k| (k as f64 * 0.3).sin()).collect();
                let mut library = given.clone();
                ldlt.solve_alone(&mut library, sides).expect("solves");
                let on = |threads: usize| {
                    let mut x = given.clone();
                    ldlt.solve_shared(sharing, raw, threads, &mut x, sides);
                    x
                };
                let one = on(1);
                let largest = library.iter().fold(0.0f64, |m, v| m.max(v.abs()));
                for (ours, library) in one.iter().zip(&library) {
                    assert!(
                        (ours - library).abs() < 1e-9 * largest,
                        "{ours} for {library}"
                    );
                }
                for threads in [2, 3, 8] {
                    assert!(on(threads) == one, "another solution on {threads} threads");
                }
                // The solver takes this way by itself.
                let mut x = given.clone();
                ldlt.solve_columns(&mut x, sides, &control).expect("solves");
                assert!(x == one, "another solution");
            }
        }
        assert_eq!(times.factorisations().0, 2);
        assert_eq!(times.solves().0, 2 * (1 + 5));
    }

    #[test]
    fn single_unknowns_are_ordered_as_they_are() {
        // A chain: no two rows have one pattern.
        let n = 20;
        let rows = (0..n)
            .map(|k: usize| (k.saturating_sub(1)..(k + 2).min(n)).collect())
            .collect();
        let a = CsrMatrix::from_pattern(rows);
        assert_eq!(pattern_blocks(&a).len(), n + 1);
        assert!(order_by_blocks(&a).expect("ordered").is_none());
        let empty = CsrMatrix::from_pattern(Vec::new());
        assert!(order_by_blocks(&empty).expect("ordered").is_none());
    }
}
