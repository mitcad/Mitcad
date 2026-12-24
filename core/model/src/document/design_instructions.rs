// SPDX-License-Identifier: MIT
//! Design Instructions (mitcad#5776): the guidance a design carries for AI
//! assistants, Markdown text such as "this component is injection
//! moulded; keep a draft of 2°". They go with the design file, also for a
//! design outside any project, as a supplement to the project's
//! instructions (`file/settings.rs`, `SharedSettings::instructions`).
//!
//! They are not a comment: they have no target, no status, no author and
//! no replies, and cannot be addressed or resolved. Setting them is an undo
//! step that recomputes nothing; empty text clears them.
//!
//! The model keeps the text only. Whether an assistant may read it is the
//! user's local decision, kept outside the design (`mitcad_mcp`'s
//! `agent_content`): a design never carries that approval.

use super::{Document, ModelError, invalid};
use crate::kernel::Kernel;

/// The longest design instructions, in characters.
pub const MAX_DESIGN_INSTRUCTIONS: usize = 100_000;

/// Instructions as the design keeps them: line ends as `\n`, trailing
/// white space of the whole text removed; empty when only white space.
pub fn normalized_instructions(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = text.trim_end();
    if trimmed.trim().is_empty() {
        String::new()
    } else {
        trimmed.to_owned()
    }
}

/// Why `text` cannot be a design's instructions: too long, or with control
/// characters other than line ends and tabs.
pub fn check_instructions(text: &str) -> Result<(), String> {
    let chars = text.chars().count();
    if chars > MAX_DESIGN_INSTRUCTIONS {
        return Err(format!(
            "the instructions are {chars} characters long; at most {MAX_DESIGN_INSTRUCTIONS} are kept"
        ));
    }
    if text
        .chars()
        .any(|c| c.is_control() && c != '\n' && c != '\t')
    {
        return Err("the instructions contain control characters".to_owned());
    }
    Ok(())
}

impl<K: Kernel> Document<K> {
    /// The design's instructions for AI assistants, empty when it has
    /// none.
    pub fn design_instructions(&self) -> &str {
        &self.state.design_instructions
    }

    /// Sets the design's instructions (empty clears them): an undo step
    /// `Design Instructions` (`Clear Design Instructions`) that recomputes
    /// nothing; none when the text does not change. Returns whether it
    /// changed.
    pub fn set_design_instructions(&mut self, text: &str) -> Result<bool, ModelError> {
        let text = normalized_instructions(text);
        check_instructions(&text).map_err(invalid)?;
        if self.state.design_instructions == text {
            return Ok(false);
        }
        let label = if text.is_empty() {
            "Clear Design Instructions"
        } else {
            "Design Instructions"
        };
        self.apply_with(|state| {
            state.design_instructions = text;
            Ok((label.to_owned(), (), false))
        })?;
        Ok(true)
    }
}
