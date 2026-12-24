// SPDX-License-Identifier: MIT
//! The conversation saved with a design (mitcad#3289) for the application's
//! Save Conversation to Model (app/agent/MainWindowChat.cpp): the snapshot
//! the chat logic made (`history_snapshot`, core/mcp/src/chat/history.rs)
//! as the single-file design's own, or written into a single-file copy
//! outside the project of a design in a project
//! (`mitcad_model::file::conversation`).

use std::path::Path;

use mitcad_model_api::ApiError;

use crate::Document;

/// A snapshot's JSON text; empty or `null`: none.
fn snapshot(text: &str) -> Result<Option<serde_json::Value>, ApiError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let value: serde_json::Value = serde_json::from_str(text)
        .map_err(|e| ApiError(format!("the conversation is no JSON: {e}")))?;
    Ok((!value.is_null()).then_some(value))
}

impl Document {
    pub(crate) fn design_conversation(&self) -> String {
        self.0
            .design_conversation()
            .map(|value| value.to_string())
            .unwrap_or_default()
    }

    pub(crate) fn set_design_conversation(&self, json: &str) -> Result<(), ApiError> {
        self.0
            .set_design_conversation(snapshot(json)?)
            .map_err(|e| ApiError(e.to_string()))
    }

    pub(crate) fn save_design_copy_with_conversation(
        &self,
        previous: &str,
        path: &str,
        json: &str,
    ) -> Result<String, ApiError> {
        let snapshot = snapshot(json)?
            .ok_or_else(|| ApiError("there is no conversation to save".to_owned()))?;
        self.0
            .save_copy_with_conversation(Path::new(previous), Path::new(path), &snapshot)
            .map_err(|e| ApiError(e.to_string()))
    }

    /// Where a save kept the conversation the project's file held
    /// (mitcad#3472); empty: none.
    pub(crate) fn take_conversation_copy(&self) -> String {
        self.0
            .take_conversation_copy()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Where a save of a trial version kept the design as it was before
    /// (mitcad#5973); empty: none.
    pub(crate) fn take_before_trial_copy(&self) -> String {
        self.0
            .take_before_trial_copy()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}
