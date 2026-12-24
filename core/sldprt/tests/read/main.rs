// SPDX-License-Identifier: MIT
//! The `.sldprt` and `.sldasm` reader on the corpus (mitcad#2929) and on
//! NIST's models (`history_nist`, the feature history, mitcad#2930), the
//! assemblies' mates (`mates_corpus`, mitcad#2930), the feature history
//! of every part of the corpus (`history_corpus`) and of a reported part
//! (`history_reported`, mitcad#4551), the stored body of a reported older
//! part (`stored_body_reported`, mitcad#4887), the regions a shared
//! sketch's cuts take on a corpus sign (`history_contours`, mitcad#5199),
//! the fillets, chamfer and shell of reported parts of 2006
//! (`history_older_blends`, mitcad#5923).
//! The three
//! whole-corpus tests (`corpus`, `history_corpus`, `mates_corpus`) are
//! ignored in `core.sldprt`: together they run far longer than its time
//! limit; the ctests `sldprt.corpus_reads.1` to `.12` of the full check run
//! them, each a twelfth of the files (`MITCAD_SLDPRT_SHARD`).
//!
//! One test binary of the crate's integration tests, the files of this
//! folder its modules (mitcad#2496). A new test file here is declared
//! below in the order of the names; a file no binary declares fails
//! repo.rust-test-groups. The ctests run each test in a process of its
//! own (core/cargo-tests.cmake), so a test sets up all it needs itself.

mod corpus;
mod history_contours;
mod history_corpus;
mod history_nist;
mod history_older_angles;
mod history_older_blends;
mod history_older_reported;
mod history_reported;
mod mates_corpus;
mod reading_time;
mod stored_body_reported;
