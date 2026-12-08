// SPDX-License-Identifier: MIT
//! The JSON api's entry points compiled for the mock kernel, here once
//! (mitcad#2867).
//!
//! The model and its api are generic over the kernel (`Document<K>`), and
//! neither crate itself makes a document of the mock kernel outside its own
//! tests. A test crate that calls `command`, `preview` or `query` on a
//! `Document<MockKernel>` would therefore compile the whole api, and the
//! model code it reaches, for the mock kernel again: the same large piece
//! in every test crate. These functions make that instance in this crate;
//! in the test profile (opt-level 1) rustc shares a generic instance an
//! upstream crate already has (`share-generics`), so a test crate that
//! depends on this one and names it (`use mitcad_model_tests_support as
//! _;`) links this copy instead of compiling its own. The tests keep
//! calling `DocumentApi` on their documents as before.
//!
//! The queries are compiled one crate lower, in
//! `mitcad-model-tests-support-queries` (mitcad#3741), so that neither
//! crate is as large as the two together; this one's commands link them
//! from there. Besides the model's test crates, the unit tests of the api,
//! of `mitcad-vcs` and of `mitcad-import` link these instances too (each a
//! dev-dependency on this crate, named with `use … as _;`): they keep
//! compiling their own crate as a test, but no longer the model code for
//! the mock kernel that their tests reach (the api's own tests) or the api
//! with it (the others).
//!
//! A test crate with a kernel of its own (a wrapper of the mock that adds
//! geometry) still compiles the api for that kernel; keep such a kernel's
//! tests together in one crate.

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::{ApiError, DocumentApi};

/// A new empty document of the mock kernel.
pub fn document() -> Document<MockKernel> {
    Document::new(MockKernel::default())
}

/// [`DocumentApi::command`] on a document of the mock kernel.
pub fn command(doc: &mut Document<MockKernel>, json: &str) -> Result<String, ApiError> {
    doc.command(json)
}

/// [`DocumentApi::preview`] on a document of the mock kernel.
pub fn preview(doc: &mut Document<MockKernel>, json: &str) -> Result<String, ApiError> {
    doc.preview(json)
}

/// [`DocumentApi::query`] on a document of the mock kernel: compiled in
/// `mitcad-model-tests-support-queries`, below this crate (mitcad#3741),
/// whose instance the commands above (a script's checks run queries) and
/// every crate above link.
pub use mitcad_model_tests_support_queries::query;
