// SPDX-License-Identifier: MIT
//! The standing waves: the lowest solutions of `K φ = k² M φ`, by a block
//! Lanczos method on `(K + σ M)⁻¹ M` with every vector kept orthogonal to
//! all before it (Golub and Van Loan, "Matrix Computations", 10.3; Grimes,
//! Lewis and Simon, "A shifted block Lanczos algorithm for solving sparse
//! symmetric generalized eigenproblems", 1994). A block finds the equal
//! frequencies of a box with equal sides, which one vector would miss.

use faer::linalg::solvers::{SelfAdjointEigen, SolveCore};
use faer::sparse::linalg::solvers::{Llt, SymbolicLlt};
use faer::sparse::{SparseColMatRef, SymbolicSparseColMatRef};
use faer::{Conj, MatMut, MatRef, Side};

use super::elements::Matrices;
use super::{AirMesh, AirModes};
use crate::air::Air;
use crate::control::Control;
use crate::error::{AcousticsError, setup};

/// The vectors of a block.
const BLOCK: usize = 6;

/// The residual a wave is found to, beside its own size: its frequency is
/// then good to about the square of it.
const FOUND: f64 = 1e-7;

/// The most vectors kept: far over what a box needs below 20 000 Hz times
/// its size.
const MOST: usize = 3000;

/// The air's matrices with the factors of `K + σ M`.
pub(super) struct Still {
    pub(super) matrices: Matrices,
    pub(super) shift: f64,
    pub(super) solver: Solver,
}

impl Still {
    fn new(mesh: &AirMesh, shift: f64) -> Result<Self, AcousticsError> {
        let matrices = mesh.matrices()?;
        let solver = Solver::new(&matrices, shift, &[])?;
        Ok(Self {
            matrices,
            shift,
            solver,
        })
    }
}

/// The factors of `K + σ M`, and of more matrices of the same pattern.
pub(super) struct Solver {
    nodes: usize,
    factor: Llt<usize, f64>,
}

impl Solver {
    /// Of `K + σ M + Σ factor · values`.
    pub(super) fn new(
        matrices: &Matrices,
        shift: f64,
        more: &[(f64, &Vec<f64>)],
    ) -> Result<Self, AcousticsError> {
        let nodes = matrices.start.len() - 1;
        // Of a symmetric matrix by rows, a row from its diagonal on is the
        // lower triangle's column.
        let mut pointers = Vec::with_capacity(nodes + 1);
        let mut rows = Vec::with_capacity(matrices.columns.len() / 2 + nodes);
        let mut values = Vec::with_capacity(matrices.columns.len() / 2 + nodes);
        pointers.push(0usize);
        for row in 0..nodes {
            for entry in matrices.start[row]..matrices.start[row + 1] {
                let column = matrices.columns[entry] as usize;
                if column >= row {
                    rows.push(column);
                    let own = matrices.stiffness[entry] + shift * matrices.mass[entry];
                    let more = more.iter().map(|(factor, values)| factor * values[entry]);
                    values.push(own + more.sum::<f64>());
                }
            }
            pointers.push(rows.len());
        }
        let pattern = SymbolicSparseColMatRef::new_checked(nodes, nodes, &pointers, None, &rows);
        let no_memory = "the computer has too little free memory for the air inside the box";
        let Ok(symbolic) = SymbolicLlt::try_new(pattern, Side::Lower) else {
            return setup(no_memory);
        };
        let matrix = SparseColMatRef::new(pattern, &values);
        match Llt::try_new_with_symbolic(symbolic, matrix, Side::Lower) {
            Ok(factor) => Ok(Self { nodes, factor }),
            Err(_) => setup(
                "the air inside the box could not be calculated: its mesh has elements that are too flat",
            ),
        }
    }

    /// Solves for the columns one after another, in place.
    pub(super) fn solve(&self, columns: &mut [f64]) {
        let nodes = self.nodes;
        let count = columns.len() / nodes;
        self.factor.solve_in_place_with_conj(
            Conj::No,
            MatMut::from_column_major_slice_mut(columns, nodes, count),
        );
    }
}

pub(super) fn product(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Takes `times` of `b` off `a`.
pub(super) fn take_off(a: &mut [f64], b: &[f64], times: f64) {
    for (a, b) in a.iter_mut().zip(b) {
        *a -= times * b;
    }
}

/// The eigenvalues, ascending, and vectors of a symmetric matrix by rows.
pub(super) fn eigen(matrix: &[f64], n: usize) -> Result<Vec<(f64, Vec<f64>)>, AcousticsError> {
    // Symmetric: its rows are its columns.
    let Ok(found) =
        SelfAdjointEigen::new(MatRef::from_column_major_slice(matrix, n, n), Side::Lower)
    else {
        return setup("the standing waves inside the box could not be calculated");
    };
    let (values, vectors) = (found.S().column_vector(), found.U());
    Ok((0..n)
        .map(|k| (values[k], (0..n).map(|i| vectors[(i, k)]).collect()))
        .collect())
}

/// The standing waves below `highest` (Hz), and the factors that found
/// them.
pub(super) fn standing_waves(
    mesh: &AirMesh,
    air: &Air,
    highest: f64,
    control: &Control,
) -> Result<(AirModes, Still), AcousticsError> {
    mesh.check()?;
    if !(highest > 0.0 && highest.is_finite()) {
        return setup("the highest frequency of the air inside must be over zero");
    }
    let most = air.wave_number(highest).powi(2);
    let shift = 0.1 * most;
    let still = Still::new(mesh, shift)?;
    control.check()?;
    let nodes = mesh.nodes.len();
    // The vectors, and M times each.
    let mut vectors: Vec<Vec<f64>> = Vec::new();
    let mut weighed: Vec<Vec<f64>> = Vec::new();
    // Column j: what the operator makes of vector j, along every vector.
    let mut made: Vec<Vec<f64>> = Vec::new();
    // Numbers without a pattern, the same each time (Marsaglia's xorshift).
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64 - 0.5
    };
    for _ in 0..BLOCK.min(nodes) {
        let vector: Vec<f64> = (0..nodes).map(|_| random()).collect();
        append(&still.matrices, &mut vectors, &mut weighed, vector);
    }
    let mut looked = 0;
    let found = loop {
        control.check()?;
        // The vectors the operator has not been put to yet.
        let (first, end) = (made.len(), vectors.len());
        let mut columns = Vec::with_capacity((end - first) * nodes);
        for one in &weighed[first..end] {
            columns.extend_from_slice(one);
        }
        if !columns.is_empty() {
            still.solver.solve(&mut columns);
        }
        for column in columns.chunks_exact(nodes) {
            let along = append(&still.matrices, &mut vectors, &mut weighed, column.to_vec());
            made.push(along);
        }
        let ended = made.len() == vectors.len() || made.len() >= MOST.min(nodes);
        if !ended && made.len() < looked + looked / 8 + 2 * BLOCK {
            continue;
        }
        looked = made.len();
        if let Some(found) = settled(&made, vectors.len(), shift, most, ended)? {
            break found;
        }
        if ended {
            return setup(
                "the box has too many standing waves below its highest frequency: choose a lower one",
            );
        }
    };
    let volume: f64 = mesh.bodies().1.iter().sum();
    let mut modes = AirModes::default();
    for (square, along) in found {
        let mut shape = vec![0.0; nodes];
        for (vector, share) in vectors.iter().zip(&along) {
            take_off(&mut shape, vector, -share);
        }
        // Orthogonal to M with a size of 1: now a mean square of 1.
        shape.iter_mut().for_each(|v| *v *= volume.sqrt());
        // The still air's own zero, within rounding.
        let square = if square < 1e-9 * most { 0.0 } else { square };
        modes
            .frequencies
            .push(square.sqrt() * air.sound_speed / std::f64::consts::TAU);
        modes.shapes.push(shape);
    }
    Ok((modes, still))
}

/// Makes a vector orthogonal to all the others and adds it, scaled to a
/// size of 1; gives its shares along them, its own last. One that lies
/// within the others adds nothing.
fn append(
    matrices: &Matrices,
    vectors: &mut Vec<Vec<f64>>,
    weighed: &mut Vec<Vec<f64>>,
    mut vector: Vec<f64>,
) -> Vec<f64> {
    let whole = product(&vector, &matrices.mass_times(&vector))
        .max(0.0)
        .sqrt();
    let mut along = vec![0.0; vectors.len()];
    // Twice is enough (Kahan and Parlett).
    for _ in 0..2 {
        for (index, (other, heavy)) in vectors.iter().zip(weighed.iter()).enumerate() {
            let share = product(&vector, heavy);
            take_off(&mut vector, other, share);
            along[index] += share;
        }
    }
    let heavy = matrices.mass_times(&vector);
    let size = product(&vector, &heavy).max(0.0).sqrt();
    if size > 1e-11 * whole {
        let scaled = |v: Vec<f64>| -> Vec<f64> { v.into_iter().map(|v| v / size).collect() };
        vectors.push(scaled(vector));
        weighed.push(scaled(heavy));
        along.push(size);
    }
    along
}

/// The squares of the wave numbers up to `most` with their shares of the
/// vectors, once each of them is settled and one above them is too.
#[allow(clippy::type_complexity)]
fn settled(
    made: &[Vec<f64>],
    vectors: usize,
    shift: f64,
    most: f64,
    ended: bool,
) -> Result<Option<Vec<(f64, Vec<f64>)>>, AcousticsError> {
    let n = made.len();
    let entry = |row: usize, column: usize| made[column].get(row).copied().unwrap_or(0.0);
    let mut matrix = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..=i {
            // Symmetric but for rounding: the entry found first is the one
            // of the later row.
            let value = entry(i, j);
            matrix[i * n + j] = value;
            matrix[j * n + i] = value;
        }
    }
    let exact = n == vectors;
    let mut found = Vec::new();
    // The largest of the operator are the lowest waves.
    for (value, along) in eigen(&matrix, n)?.into_iter().rev() {
        let mut rest = 0.0;
        for row in n..vectors {
            let share: f64 = (0..n)
                .map(|column| entry(row, column) * along[column])
                .sum();
            rest += share * share;
        }
        let good = value > 0.0 && rest.sqrt() <= FOUND * value;
        if !good && !(exact && value > 0.0) {
            return Ok(None);
        }
        let square = 1.0 / value - shift;
        if square > most {
            return Ok(Some(found));
        }
        found.push((square, along));
    }
    // Every wave the mesh has lies below: only when there is no more.
    Ok((exact && ended).then_some(found))
}
