// SPDX-License-Identifier: MIT
//! My Part Numbers, the user's own list of suppliers' part numbers
//! (mitcad#6168, `mitcad_model::part_numbers`; see
//! `reference/linked-designs.md`, "My Part Numbers"): the commands
//! `import_my_part_numbers` and `remove_my_part_numbers`, and the
//! `my_part_numbers` query. The list is a file of the user's library
//! folder: the commands change no design and make no undo step. The
//! library commands of the same names do the same without a document.

use serde::Deserialize;
use serde_json::Value;

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::part_numbers::{self, Headings, LibrarySizes};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(super) enum PartNumberCommand {
        "import_my_part_numbers" => Import {
            /// The list as CSV.
            text: String,
            /// Only says what the import would do.
            #[serde(default)]
            check: bool,
            /// Further headings by a column's key.
            #[serde(default)]
            headings: Headings,
        },
        "remove_my_part_numbers" => Remove { supplier: String },
    }
}

/// The `my_part_numbers` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PartNumbersQuery {
    /// Also the list as CSV.
    #[serde(default)]
    csv: bool,
}

/// The sizes of designations in the libraries the document's resolver
/// reads; none without one.
fn sizes<K: Kernel>(doc: &Document<K>, designations: &[String]) -> Result<LibrarySizes, String> {
    match doc.link_resolver() {
        Some(resolver) => resolver.library_sizes(designations),
        None => Ok(LibrarySizes {
            sizes: vec![None; designations.len()],
            suppliers: Vec::new(),
        }),
    }
}

/// Runs a command of the list.
pub(super) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: PartNumberCommand,
) -> Result<Value, ApiError> {
    let find = |designations: &[String]| sizes(doc, designations);
    match command {
        PartNumberCommand::Import {
            text,
            check,
            headings,
        } => part_numbers::import_json(&text, check, &headings, &find),
        PartNumberCommand::Remove { supplier } => part_numbers::remove_json(&supplier, &find),
    }
    .map_err(ApiError)
}

/// The `my_part_numbers` query's answer.
pub(super) fn list_json<K: Kernel>(
    doc: &Document<K>,
    query: &PartNumbersQuery,
) -> Result<Value, ApiError> {
    let find = |designations: &[String]| sizes(doc, designations);
    part_numbers::list_json(query.csv, &find).map_err(ApiError)
}
