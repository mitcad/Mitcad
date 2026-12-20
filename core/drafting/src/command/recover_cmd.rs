// SPDX-License-Identifier: MIT
//! Recover (mitcad#5229) typed at the command line (`recover`): asks for
//! the damaged drawing file, a `.dxf` or `.dwg` file that is there (a
//! relative path against the design's folder, as Attach External
//! Reference takes it). The command changes no drawing and reads no file:
//! the response's `recover` asks the app to read the file as far as it
//! can be read into a new design (`drafting_import_dxf` or
//! `drafting_import_dwg` with `recover`, [`crate::recover`]), as File ›
//! Open's offer does. Where the command line may read no files (an agent
//! over MCP), it is refused in words, as the external reference commands
//! are.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{Ask, Command, Context, Request, Step, Value};
use crate::space::{Drafting, SpaceId};
use crate::xref::{XrefFiles, is_drawing_file};

/// Why a file cannot be read here.
const NO_FILES: &str = "Recover reads a drawing file, which this command line cannot open here.";

/// What a Recover that finished asks the app to open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoverRequest {
    /// The damaged file, an absolute path.
    pub path: String,
}

/// The command `recover`.
#[derive(Default)]
pub struct RecoverCommand {
    path: Option<String>,
    files: Option<Arc<XrefFiles>>,
}

/// A new run of Recover.
pub fn make_recover() -> Box<dyn Command> {
    Box::<RecoverCommand>::default()
}

impl Command for RecoverCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        Request::new(Ask::Text, "Drawing file to recover")
    }

    fn take(&mut self, value: Value, _cx: &mut Context<'_>) -> Result<Step, String> {
        let files = self.files.as_deref().ok_or_else(|| NO_FILES.to_string())?;
        let Value::Text(typed) = value else {
            return Err("Type the damaged drawing file's path.".to_string());
        };
        let typed = typed.trim().trim_matches('"');
        let file = files.file(typed);
        if !is_drawing_file(&file) {
            return Err(format!("“{typed}” is no .dxf or .dwg file that is there."));
        }
        self.path = Some(file.to_string_lossy().into_owned());
        Ok(Step::Done)
    }

    fn given_files(&mut self, files: Option<Arc<XrefFiles>>) {
        self.files = files;
    }

    fn recover(&self) -> Option<RecoverRequest> {
        self.path.clone().map(|path| RecoverRequest { path })
    }
}
