// SPDX-License-Identifier: MIT
//! AI assistant content for the application (mitcad#5776): the user's
//! local store of approvals (`mitcad_mcp::agent_content::ApprovalStore`),
//! what each open document may disclose, and the checks the chat runs on
//! what it attaches to a message. The rules are `mitcad_mcp`'s; this is
//! their bridge.

use std::path::{Path, PathBuf};

use mitcad_mcp::agent_content::{self, ApprovalStore, Disclosure};
use mitcad_mcp::agent_content_cli;
use mitcad_model_api::ApiError;
use serde_json::{Value, json};

/// The store with its file.
pub struct AgentApprovals {
    path: Option<PathBuf>,
    store: ApprovalStore,
    problem: String,
}

pub fn new_agent_approvals(path: &str) -> Box<AgentApprovals> {
    let path = if path.is_empty() {
        agent_content::default_store_path()
    } else {
        Some(PathBuf::from(path))
    };
    let mut approvals = AgentApprovals {
        path,
        store: ApprovalStore::default(),
        problem: String::new(),
    };
    approvals.reload();
    Box::new(approvals)
}

/// What the store lets assistants read of the design file at `path`, in the
/// project at `project` (none: in no project), as the headless server and
/// `mitcad-cli ai-content` know it: the instructions of the project's
/// marker and of the design, the approvals of both sources.
pub fn file_disclosure(
    store: &ApprovalStore,
    document: &str,
    path: &Path,
    project: Option<&Path>,
    design_text: &str,
) -> Disclosure {
    let project_text = project
        .map(|root| {
            mitcad_model::file::settings::ProjectSettings::read(root)
                .0
                .shared
                .instructions
        })
        .unwrap_or_default();
    let project_source = project.map(agent_content::project_source);
    Disclosure::from_store(
        store,
        document,
        &agent_content::design_source(Some(path), document),
        project_source.as_deref(),
        &project_text,
        design_text,
    )
}

/// A design file opened for `mitcad-cli ai-content`: read, not recomputed.
struct DesignContent {
    document: Box<crate::Document>,
    path: PathBuf,
    project: Option<PathBuf>,
    comments: Value,
    notebook: Value,
}

impl DesignContent {
    fn open(path: &Path) -> Result<Self, String> {
        // The file itself, as the headless server names a design's source.
        let path = std::fs::canonicalize(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        let document = crate::load_design(&path.to_string_lossy()).map_err(|e| e.to_string())?;
        let comments = answer(&document, &json!({"query": "comments"}))?;
        let notebook = answer(&document, &json!({"query": "notebook_pieces"}))?;
        let project =
            mitcad_model::Project::find(&path).map(|project| project.root().to_path_buf());
        Ok(Self {
            document,
            path,
            project,
            comments,
            notebook,
        })
    }
}

/// A query's answer.
pub(crate) fn answer(document: &crate::Document, query: &Value) -> Result<Value, String> {
    let answer = document
        .query(&query.to_string())
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&answer).map_err(|e| e.to_string())
}

impl agent_content_cli::Content for DesignContent {
    fn title(&self) -> String {
        self.path
            .file_stem()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    fn disclosure(&self, store: &ApprovalStore) -> Disclosure {
        file_disclosure(
            store,
            "D1",
            &self.path,
            self.project.as_deref(),
            self.document.0.design_instructions(),
        )
    }

    fn comments(&self) -> &Value {
        &self.comments
    }

    fn notebook(&self) -> Option<&Value> {
        Some(&self.notebook)
    }

    fn image(&self, comment: &str, image: &str) -> Result<Vec<u8>, String> {
        let asked = if comment.is_empty() {
            json!({"query": "notebook_file", "name": image})
        } else {
            json!({"query": "comment_attachment", "comment": comment, "id": image})
        };
        let image = answer(&self.document, &asked)?;
        mitcad_model::library::decode_base64(image["data"].as_str().unwrap_or(""))
    }
}

/// `mitcad-cli ai-content` with the arguments after it (mitcad#6100): the
/// exit status, 0 done, 1 refused or not approved, 2 wrong arguments. The
/// one caller is `mitcad-cli`'s own command line: the MCP server, which
/// runs in the same program, has no way to it.
pub fn agent_content_command(arguments: Vec<String>) -> i32 {
    use std::io::IsTerminal as _;
    let request = match agent_content_cli::parse(&arguments) {
        Ok(request) => request,
        Err(problem) => {
            eprintln!("mitcad-cli: {problem}\n{}", agent_content_cli::USAGE);
            return 2;
        }
    };
    let store = agent_content::default_store_path();
    let input = std::io::stdin();
    let output = std::io::stdout();
    let interactive = input.is_terminal() && output.is_terminal();
    let done = DesignContent::open(&request.design).and_then(|content| {
        agent_content_cli::run(
            &request,
            &content,
            store.as_deref(),
            &mut agent_content_cli::Terminal {
                input: &mut input.lock(),
                output: &mut output.lock(),
                interactive,
            },
        )
    });
    match done {
        Ok(true) => 0,
        Ok(false) => 1,
        Err(problem) => {
            eprintln!("mitcad-cli: {problem}");
            1
        }
    }
}

/// The lines of `mitcad-cli`'s usage for it.
pub fn agent_content_usage() -> String {
    agent_content_cli::USAGE.to_owned()
}

/// A JSON text, or null when empty or not JSON.
fn parsed(text: &str) -> Option<Value> {
    if text.trim().is_empty() {
        return None;
    }
    serde_json::from_str(text).ok()
}

/// A disclosure's JSON, or None when it cannot be read (nothing is then
/// disclosed).
fn disclosure_of(text: &str) -> Option<Disclosure> {
    parsed(text).and_then(|value| Disclosure::from_json(&value).ok())
}

impl AgentApprovals {
    pub fn path(&self) -> String {
        self.path
            .as_deref()
            .map(|path| path.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn problem(&self) -> String {
        self.problem.clone()
    }

    pub fn reload(&mut self) {
        let Some(path) = self.path.clone() else {
            self.problem = "no folder for the approvals is known".to_owned();
            self.store = self.store.unsaved_only();
            return;
        };
        // A design without a file keeps its approvals in memory only: they
        // survive the reload.
        let unsaved = self.store.unsaved_only();
        match ApprovalStore::load(&path) {
            Ok(mut store) => {
                store.merge_from(&unsaved);
                self.store = store;
                self.problem.clear();
            }
            Err(problem) => {
                self.store = unsaved;
                self.problem = problem;
            }
        }
    }

    /// Changes the store as `change` does: the file read again first (so
    /// that another MitCad's approvals are kept), then saved.
    fn change<T>(&mut self, change: impl FnOnce(&mut ApprovalStore) -> T) -> Result<T, ApiError> {
        self.reload();
        let result = change(&mut self.store);
        let Some(path) = self.path.clone() else {
            return Err(ApiError(
                "the approvals cannot be saved: no folder for them is known".to_owned(),
            ));
        };
        self.store.save(&path).map_err(|problem| {
            self.problem = problem.clone();
            ApiError(problem)
        })?;
        self.problem.clear();
        Ok(result)
    }

    pub fn disclosure(
        &self,
        document: &str,
        design_source: &str,
        project_source: &str,
        project_instructions: &str,
        design_instructions: &str,
    ) -> String {
        Disclosure::from_store(
            &self.store,
            document,
            design_source,
            Some(project_source).filter(|source| !source.is_empty()),
            project_instructions,
            design_instructions,
        )
        .to_json()
        .to_string()
    }

    pub fn approve(
        &mut self,
        source: &str,
        item: &str,
        digest: &str,
        text: &str,
    ) -> Result<bool, ApiError> {
        if source.is_empty() || item.is_empty() || digest.is_empty() {
            return Err(ApiError(
                "an approval needs the content's source, item and digest".to_owned(),
            ));
        }
        self.change(|store| store.approve(source, item, digest, text))
    }

    pub fn revoke(&mut self, source: &str, item: &str) -> Result<usize, ApiError> {
        let item = Some(item).filter(|item| !item.is_empty());
        self.change(|store| store.revoke(source, item))
    }

    pub fn set_disabled(
        &mut self,
        design_source: &str,
        scope: &str,
        disabled: bool,
    ) -> Result<bool, ApiError> {
        self.change(|store| store.set_disabled(design_source, scope, disabled))
    }

    /// Open Without AI Instructions (mitcad#6100): both scopes disabled for
    /// each of these designs, saved once. Whether anything changed.
    pub fn disable_instructions(&mut self, design_sources: Vec<String>) -> Result<bool, ApiError> {
        self.change(|store| store.disable_instructions(&design_sources))
    }

    pub fn rename_source(&mut self, from: &str, to: &str) -> Result<bool, ApiError> {
        self.change(|store| store.rename_source(from, to))
    }

    pub fn review_items(&self, disclosure: &str, comments: &str, notebook: &str) -> String {
        let Some(disclosure) = disclosure_of(disclosure) else {
            return "[]".to_owned();
        };
        agent_content::review_items(
            &disclosure,
            parsed(comments).as_ref(),
            parsed(notebook).as_ref(),
            &self.store,
        )
        .to_string()
    }
}

pub fn agent_pending_counts(disclosure: &str, comments: &str, notebook: &str) -> String {
    match disclosure_of(disclosure) {
        Some(disclosure) => agent_content::pending_counts(
            &disclosure,
            parsed(comments).as_ref(),
            parsed(notebook).as_ref(),
        )
        .to_string(),
        None => "{\"total\": 0}".to_owned(),
    }
}

/// `agent_content::own_items` of two `review_items` answers.
pub fn agent_own_items(before: &str, after: &str) -> String {
    let items = |text: &str| parsed(text).unwrap_or_else(|| json!([]));
    agent_content::own_items(&items(before), &items(after)).to_string()
}

/// `agent_content::waiting_on` of a `review_items` answer, for a page (or
/// none, empty) and these to-dos (a JSON array of ids).
pub fn agent_waiting_on(items: &str, notebook: &str, page: &str, todos: &str) -> String {
    let todos: Vec<String> = parsed(todos)
        .and_then(|ids| serde_json::from_value(ids).ok())
        .unwrap_or_default();
    agent_content::waiting_on(
        &parsed(items).unwrap_or_else(|| json!([])),
        &parsed(notebook).unwrap_or(Value::Null),
        page,
        &todos,
    )
    .to_string()
}

/// Whether everything of a `notebook_pieces` answer is approved.
pub fn agent_all_approved(notebook: &str, disclosure: &str) -> bool {
    parsed(notebook).is_some_and(|shown| {
        agent_content::all_approved(&shown, disclosure_of(disclosure).as_ref())
    })
}

/// Why an assistant's export of a drawing is refused while a page on it is
/// not approved.
pub fn agent_drawing_withheld() -> String {
    agent_content::DRAWING_WITHHELD.to_owned()
}

pub fn agent_filter_comments(comments: &str, disclosure: &str) -> String {
    let Some(comments) = parsed(comments) else {
        return "{\"comments\": [], \"withheld\": 0}".to_owned();
    };
    agent_content::filter_comments(&comments, disclosure_of(disclosure).as_ref()).to_string()
}

pub fn agent_instructions_answer(disclosure: &str) -> String {
    let disclosure = disclosure_of(disclosure);
    let document = disclosure
        .as_ref()
        .map(|d| d.document.clone())
        .unwrap_or_default();
    agent_content::instructions_answer(disclosure.as_ref(), &document).to_string()
}

pub fn agent_design_source(path: &str, unsaved_key: &str) -> String {
    let path = Some(path).filter(|path| !path.is_empty()).map(Path::new);
    agent_content::design_source(path, unsaved_key)
}

pub fn agent_project_source(root: &str) -> String {
    agent_content::project_source(Path::new(root))
}

pub fn agent_instructions_digest(text: &str) -> String {
    agent_content::instructions_digest(text)
}
