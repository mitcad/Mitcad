// SPDX-License-Identifier: MIT
//! An export that writes a package of files, a URDF robot description's
//! folder (mitcad#6158). Its files are known only once the export has
//! prepared them, so both servers give the export a check of each file
//! ([`Workspace::check_package_file`]), run before the first is written.
//! The live application's export runs as a model job: the application adds
//! its folders for designs to the command, as it does to a print import's
//! (mitcad#4404), and the bridge (`core/ffi/src/mcp.rs`) takes them out.

use serde_json::Value;

use crate::print_import::{FOLDERS_FIELD, take_folder_workspace};
use crate::workspace::Workspace;

/// The field the live application adds beside [`FOLDERS_FIELD`]
/// (`app/MainWindowMcp.cpp#MainWindow::mcpExport`): whether existing files
/// may be replaced, the call's `overwrite`.
pub const OVERWRITE_FIELD: &str = "mcp_overwrite";

/// Whether `command` exports a package of files.
pub fn is_package_export(command: &Value) -> bool {
    command["cmd"] == "export" && command["format"] == "urdf"
}

/// Whether `command` is a live agent's package export: one the application
/// gave its folders for designs.
pub fn is_folder_package_export(command: &Value) -> bool {
    is_package_export(command) && command.get(FOLDERS_FIELD).is_some()
}

/// The folders for designs and `overwrite` the application gave a live
/// agent's package export, taken out of `command`.
pub fn take_package_folders(command: &mut Value) -> Result<(Workspace, bool), String> {
    let overwrite = command
        .as_object_mut()
        .and_then(|map| map.remove(OVERWRITE_FIELD))
        == Some(Value::Bool(true));
    Ok((take_folder_workspace(command)?, overwrite))
}

#[cfg(test)]
#[path = "package_export_tests.rs"]
mod tests;
