// SPDX-License-Identifier: MIT
//! `model_import` (mitcad#4405, docs/mcp.md): a mesh or CAD file read into
//! the design with `import_file` (`.par`, `.psm` and `.asm` files with
//! `import_par`, mitcad#6766). The call is checked by
//! `mitcad_mcp::model_import`; a path by the server's folders (headless:
//! the workspace here; live: the application's folders for designs,
//! `app/MainWindowMcp.cpp`). Bytes sent inline are written to a private
//! file of the process's own, named as the call names the file, in a new
//! folder of its own that only this user can read; the import reads it
//! there, and the file and its folder are removed after the import. The
//! private file and the live plan are `mitcad_mcp::model_import`'s
//! (`InlineFile`, `live_plan`), where their unit tests run (`core.mcp`,
//! mitcad#4433: this crate has no test binary).

use std::path::Path;

use mitcad_mcp::model_import::{
    ImportSource, InlineFile, import_command, import_source, live_plan, remove_inline_file,
};
use serde_json::{Value, json};

use super::{CadBackend, parse_result, path_text, string, success};
use mitcad_mcp::ToolResult;

impl CadBackend {
    /// The headless `model_import`: a file in the workspace, or the bytes
    /// sent inline, imported into the document in one undo step.
    pub(super) fn import(&mut self, arguments: &Value) -> Result<ToolResult, String> {
        self.require_writable()?;
        let id = string(arguments, "document")?;
        self.document(id)?;
        // The answer names the file as the call gave it: its canonical
        // path in the workspace, or the name of the bytes sent inline.
        let (inline, path, field, named) = match import_source(arguments)? {
            ImportSource::Path(given) => {
                let path = path_text(&self.workspace.read_path(&given)?)?.to_owned();
                (None, path.clone(), "path", path)
            }
            ImportSource::Data { filename, bytes } => {
                let inline = InlineFile::write(&filename, &bytes)?;
                let path = path_text(inline.path())?.to_owned();
                (Some(inline), path, "filename", filename)
            }
        };
        let command = import_command(&path, arguments);
        let opened = self.document_mut(id)?;
        let result = opened.document.command(&command.to_string());
        // The private file goes before the answer, imported or not.
        drop(inline);
        let result = parse_result(&result.map_err(|e| e.to_string())?)?;
        let mut answer = json!({"document": id, "result": result});
        answer[field] = json!(named);
        success(answer)
    }
}

/// The live `model_import` (mitcad#4405): `mitcad_mcp::model_import::live_plan`
/// of the call, as JSON text: for a path `{"path", "extensions", "command"}`,
/// for inline bytes `{"temporary", "filename", "command"}` with the private
/// file written, which [`mcp_import_done`] removes after the import.
pub fn mcp_import_plan(arguments: &str) -> Result<String, crate::ApiError> {
    let arguments: Value = serde_json::from_str(arguments)
        .map_err(|error| crate::ApiError(format!("invalid MCP import JSON: {error}")))?;
    live_plan(&arguments)
        .map(|plan| plan.to_string())
        .map_err(crate::ApiError)
}

/// Removes the private file of a live `model_import`'s inline bytes and its
/// folder ([`mcp_import_plan`]'s `temporary`); any other path is left as
/// it is.
pub fn mcp_import_done(temporary: &str) {
    remove_inline_file(Path::new(temporary));
}
