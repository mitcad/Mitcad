<!-- SPDX-License-Identifier: MIT -->
# faer: the licence texts of the simulation's sparse direct solver

The direct solver of the simulation (`core/fea`, mitcad#3331) is faer's
sparse LDLᵀ factorisation with its approximate minimum degree ordering.
faer is a crates.io dependency of `core/fea` (`core/fea/Cargo.toml`,
locked in `core/Cargo.lock`), not vendored code: only its licence texts
are here, so that the packages carry them (`licenses/faer`).

- Source: https://codeberg.org/sarah-quinones/faer, the crate `faer`
  0.24.4 on crates.io.
- Licence: MIT (`LICENSE-MIT`, copied from the repository; the crate's
  package declares `license = "MIT"`).
- faer's package also carries the licences of the algorithms it ported
  (copied unchanged from the crate): SuiteSparse's AMD ordering, which the
  direct solver uses (`COPYING.SUITE_SPARSE.AMD.BSD`, BSD-3-Clause), and
  COLAMD (`COPYING.SUITE_SPARSE.COLAMD.BSD`, BSD-3-Clause), LAPACK's
  routines (`COPYING.LAPACK.BSD`, BSD-3-Clause) and a divide and conquer
  SVD (`COPYING.EIGEN.MPL2`, MPL-2.0). MitCad calls none of the last
  three; the MPL-2.0 code's source is faer's, at the links above.
