// SPDX-License-Identifier: MIT
//! The `.sldprt` and `.sldasm` reader on the corpus (mitcad#2929): the
//! assemblies' mates (`mates_corpus`, mitcad#2930), the feature history
//! of every part of the corpus (`history_corpus`), the walls of
//! a cut that takes its listed regions (`history_contours`, mitcad#6490),
//! the angles of an older part (`history_older_angles`), the region lists,
//! left-out copies and text of parts that did not replay
//! (`history_lists_reported`, mitcad#7117), the region lists that edges of
//! the face under the sketch close too (`history_lists_face_edges`,
//! mitcad#7130) and a part's reading time (`reading_time`). The three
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
mod history_lists_face_edges;
mod history_lists_reported;
mod history_older_angles;
mod mates_corpus;
mod reading_time;
