// SPDX-License-Identifier: MIT
//! The JSON api's queries compiled for the mock kernel, here once, below
//! `mitcad-model-tests-support` (mitcad#3741).
//!
//! The api's commands reach its queries too (a script's checks run them),
//! so the support crate, which compiles the commands for the mock kernel
//! (mitcad#2867), used to compile both in one large crate. The queries,
//! and the model code they reach, are compiled here instead; the support
//! crate depends on this one and, as every crate above it, links this
//! instance (rustc's `share-generics` at the test profile's opt-level 1)
//! instead of compiling its own. Two smaller crates, so that neither books
//! the memory the one crate did in the Rust test build.

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::{ApiError, DocumentApi};

/// [`DocumentApi::query`] on a document of the mock kernel.
pub fn query(doc: &Document<MockKernel>, json: &str) -> Result<String, ApiError> {
    doc.query(json)
}
