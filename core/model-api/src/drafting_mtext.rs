// SPDX-License-Identifier: MIT
//! A multiline text as the in-place editor shows and gives it back
//! (mitcad#5222; `reference/drafting.md` "2D drafting: rich multiline texts"): the
//! queries `drafting_mtext_format` (a multiline text's codes as
//! paragraphs with their properties and spans with their formats) and
//! `drafting_mtext_codes` (such paragraphs as codes again). Neither reads
//! a drawing: they turn a text from one form into the other.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::drafting::text::codes::typed_to_mtext;
use mitcad_model::drafting::text::rich::{RichParagraph, from_rich, to_rich};

/// The `drafting_mtext_format` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingMTextFormatQuery {
    /// The text as a command asks it: its codes, a line break a new
    /// paragraph.
    text: String,
}

/// The `drafting_mtext_codes` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingMTextCodesQuery {
    /// The paragraphs as `drafting_mtext_format` gives them.
    paragraphs: Vec<RichParagraph>,
}

/// Runs `drafting_mtext_format`: `{"paragraphs": [...]}`.
pub(crate) fn format(query: &DraftingMTextFormatQuery) -> Result<Value, ApiError> {
    let paragraphs = to_rich(&typed_to_mtext(&query.text));
    Ok(json!({ "paragraphs": paragraphs }))
}

/// Runs `drafting_mtext_codes`: `{"text": "..."}`, the codes a command
/// takes.
pub(crate) fn codes(query: &DraftingMTextCodesQuery) -> Result<Value, ApiError> {
    Ok(json!({ "text": from_rich(&query.paragraphs) }))
}
