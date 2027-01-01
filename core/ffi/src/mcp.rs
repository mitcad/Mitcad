// SPDX-License-Identifier: MIT
//! Headless CAD tools and live GUI protocol state for local MCP transports.
//! Document IO stays in the chosen headless workspace; live tools have no IO.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use mitcad_mcp::{Backend, LiveSession, TimelineMode, ToolResult, Vocabulary};
use mitcad_model::features::{Continuity, FilletSizeDef};
use mitcad_model::kernel::Kernel;
use mitcad_model::{BlobStore, FeatureDef, FeatureUid, Sha256};
use mitcad_model_api::classes::{self, ApiClass};
use serde_json::{Map, Value, json};

use crate::Document;
use crate::Model;
use crate::memory::OpeningDesign;

// model_render's ray-traced picture (mitcad#1489).
mod raytrace;
// model_render's fast picture, headless and live (mitcad#1486, mitcad#1487).
mod render;
// Workspace-only, design-only print profile sources; the preparation and
// its folder rules are mitcad-mcp's (mitcad#4488).
mod print_import;
// model_export's plan (mitcad#689, mitcad#4333), with its tests in
// mitcad-mcp (mitcad#4444).
use mitcad_mcp::export_plan::export_plan;
// model_import: a mesh or CAD file by path or inline (mitcad#4405).
mod model_import;
pub use model_import::{mcp_import_done, mcp_import_plan};
// A live agent's print import from the folders for designs (mitcad#4404).
pub(crate) use print_import::is_folder_print_import;
// A URDF package's files checked before the first is written, a live
// agent's against the folders for designs (mitcad#6158).
pub(crate) use mitcad_mcp::package_export::is_folder_package_export;
use mitcad_mcp::package_export::{is_package_export, take_package_folders};
// The folders a server reads and writes in, with their tests in mitcad-mcp
// (mitcad#4488).
use mitcad_mcp::print_import::validate_live_print_import;
use mitcad_mcp::workspace::{MAX_DOCUMENT_BYTES, Workspace, path_text, read_bounded};

const MAX_DOCUMENTS: usize = 64;
const MAX_BLOB_BYTES: u64 = 256 * 1024 * 1024;
/// The most edges or faces of a failed fillet or chamfer that MCP tries
/// one at a time to say which fail (mitcad#1587).
const MAX_ALONE: usize = 100;

/// How long a `model_command` may have taken for a failed fillet's edges
/// still to be tried one at a time (mitcad#7909): the command itself and
/// the tries so far. A fillet that took this long to fail takes as long
/// again for its edges, and the client waits for all of it.
const ALONE_BUDGET: Duration = Duration::from_secs(5);

/// The time of a request that tries a failed fillet's edges one at a time.
struct AloneTime {
    /// What the request had taken when the tries began.
    before: Duration,
    start: Instant,
    /// Whether an edge was tried, in a preview that is there still.
    previewed: bool,
}

impl AloneTime {
    fn is_spent(&self) -> bool {
        // (Longer on a slower machine's tests, as the kernel's own limit.)
        let budget = ALONE_BUDGET * mitcad_model::abandon::test_time_scale();
        self.before.saturating_add(self.start.elapsed()) >= budget
    }
}

/// A pure edit plan: the UI retains consent, policy, backups and atomic writes.
pub fn plan_codex_mcp_config(
    current: &str,
    bridge: &str,
    leading: &str,
    replace_existing: bool,
) -> String {
    match connect_arguments(leading) {
        Some(arguments) => {
            let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
            mitcad_mcp::assistant_setup::plan_codex_launch(
                current,
                bridge,
                &arguments,
                replace_existing,
            )
            .to_string()
        }
        None => json!({"status": "invalid", "error": "The bridge's arguments are not a list of strings.",
            "backup_required": false})
        .to_string(),
    }
}

pub fn verify_codex_mcp_config(before: &str, after: &str, bridge: &str, leading: &str) -> String {
    match connect_arguments(leading) {
        Some(arguments) => {
            let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
            mitcad_mcp::assistant_setup::verify_codex_launch(before, after, bridge, &arguments)
                .to_string()
        }
        None => {
            json!({"valid": false, "error": "The bridge's arguments are not a list of strings."})
                .to_string()
        }
    }
}

/// The bridge's arguments to connect: `leading` (a JSON array of strings,
/// or empty for none), then `mcp --connect`.
fn connect_arguments(leading: &str) -> Option<Vec<String>> {
    let mut arguments: Vec<String> = if leading.trim().is_empty() {
        Vec::new()
    } else {
        serde_json::from_str(leading).ok()?
    };
    arguments.extend(["mcp".to_owned(), "--connect".to_owned()]);
    Some(arguments)
}

/// Package only the application's installed native launcher, without executing it.
pub fn build_mcp_bundle(manifest: &str, launcher_path: &str) -> Result<Vec<u8>, crate::ApiError> {
    let launcher = fs::File::open(launcher_path).map_err(|error| {
        crate::ApiError(format!(
            "Cannot read the bundled assistant launcher: {error}"
        ))
    })?;
    if !launcher
        .metadata()
        .map_err(|error| crate::ApiError(error.to_string()))?
        .is_file()
    {
        return Err(crate::ApiError(
            "The bundled assistant launcher is not a regular file.".to_owned(),
        ));
    }
    let mut bytes = Vec::new();
    launcher
        .take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            crate::ApiError(format!(
                "Cannot read the bundled assistant launcher: {error}"
            ))
        })?;
    mitcad_mcp::assistant_setup::mcp_bundle(manifest, &bytes).map_err(crate::ApiError)
}

/// Reads requests from stdin and writes only MCP messages to stdout. Its
/// model commands, and the recompute of a design it opens, run under the
/// memory guard (mitcad#1480): one that would run the server out of
/// memory fails with an error result that says so, the document as it
/// was, and the server answers the next call. `memory_limit_mib`: a limit
/// of the commands' own beside the process's limits (0 for none).
pub fn run_mcp(
    workspace: &str,
    read_only: bool,
    memory_limit_mib: f64,
) -> Result<(), crate::ApiError> {
    crate::command_memory::guard_command_memory(memory_limit_mib);
    let backend = CadBackend::new(workspace, read_only).map_err(crate::ApiError)?;
    mitcad_mcp::serve(io::stdin().lock(), io::stdout().lock(), backend)
        .map_err(|error| crate::ApiError(error.to_string()))
}

/// run_mcp with model_render's ray-traced pictures (mitcad#1489).
pub fn run_mcp_raytraced(
    workspace: &str,
    read_only: bool,
    memory_limit_mib: f64,
    raytracer: cxx::UniquePtr<crate::ffi::McpRaytracer>,
) -> Result<(), crate::ApiError> {
    crate::command_memory::guard_command_memory(memory_limit_mib);
    let mut backend = CadBackend::new(workspace, read_only).map_err(crate::ApiError)?;
    backend.raytracer = raytracer;
    mitcad_mcp::serve(io::stdin().lock(), io::stdout().lock(), backend)
        .map_err(|error| crate::ApiError(error.to_string()))
}

/// Protocol state only; the GUI retains its document and model worker.
pub struct LiveMcpSession(LiveSession);

pub fn new_live_mcp_session() -> Box<LiveMcpSession> {
    // The print libraries' queries and commands, which the live server runs
    // when the user allows it (mitcad#2224): model_reference gives them
    // with what says when they run.
    let mut names = vocabulary().clone();
    names.commands.extend(
        mitcad_mcp::print_library::COMMANDS
            .iter()
            .map(|name| (*name).to_owned()),
    );
    // A slicer's settings imported into the design from the folders for
    // designs (mitcad#4404), as the headless server takes them from its
    // workspace.
    names.commands.extend(
        ["import_print_profile", "import_slicer_presets"]
            .iter()
            .map(|name| (*name).to_owned()),
    );
    names.commands.sort();
    names.commands.dedup();
    names.queries.extend(
        mitcad_mcp::print_library::QUERIES
            .iter()
            .map(|name| (*name).to_owned()),
    );
    names.queries.sort();
    Box::new(LiveMcpSession(LiveSession::with_vocabulary(names)))
}

/// The names MCP permits (mitcad#714), by their classes: what
/// `model_reference` lists and an unknown name's error names.
/// Without the unfinished features the program hides (mitcad#7998).
fn vocabulary() -> &'static Vocabulary {
    static NAMES: OnceLock<Vocabulary> = OnceLock::new();
    static WITHOUT_HIDDEN: OnceLock<Vocabulary> = OnceLock::new();
    let hides = mitcad_model::unfinished::hidden().next().is_some();
    let names = if hides { &WITHOUT_HIDDEN } else { &NAMES };
    names.get_or_init(|| {
        let owned = |names: &[&str]| -> Vec<String> {
            names.iter().map(|name| (*name).to_owned()).collect()
        };
        Vocabulary {
            queries: owned(&classes::external_queries()),
            commands: owned(&classes::external_commands()),
            features: owned(<mitcad_model::FeatureDef>::TYPE_NAMES),
        }
    })
}

impl LiveMcpSession {
    pub fn prepare_mcp(&mut self, message: &str) -> Result<String, crate::ApiError> {
        let prepared = self.0.prepare_text(message).map_err(crate::ApiError)?;
        Ok(prepared.into_plan().to_string())
    }

    pub fn finish_mcp(&mut self, value: &str, is_error: bool) -> Result<String, crate::ApiError> {
        // Parse before finishing, so a malformed application result cannot
        // silently lose the pending request ID.
        let value = serde_json::from_str(value)
            .map_err(|error| crate::ApiError(format!("invalid live MCP tool result: {error}")))?;
        self.0
            .finish(value, is_error)
            .map(|response| response.to_string())
            .map_err(crate::ApiError)
    }

    /// The application's comments (mitcad#1119), the `comments` query's
    /// answer: the `mitcad://comments` resource. The notification to send
    /// the client when it subscribed and they changed; empty otherwise.
    pub fn set_mcp_comments(&mut self, comments: &str) -> Result<String, crate::ApiError> {
        let comments = serde_json::from_str(comments)
            .map_err(|error| crate::ApiError(format!("invalid comments JSON: {error}")))?;
        Ok(self
            .0
            .set_comments(comments)
            .map(|notification| notification.to_string())
            .unwrap_or_default())
    }

    /// The guide step's state (mitcad#2012): the `mitcad://ui-guide`
    /// resource. The notification to send the client when it subscribed and
    /// the state changed; empty otherwise.
    pub fn set_mcp_guide(&mut self, state: &str) -> Result<String, crate::ApiError> {
        let state = serde_json::from_str(state)
            .map_err(|error| crate::ApiError(format!("invalid guide step JSON: {error}")))?;
        Ok(self
            .0
            .set_guide_step(state)
            .map(|notification| notification.to_string())
            .unwrap_or_default())
    }

    /// The view's camera (mitcad#3224): the `mitcad://camera` resource,
    /// given at most once per drawn frame. The notification to send the
    /// client when it subscribed and the camera changed; empty otherwise.
    pub fn set_mcp_camera(&mut self, state: &str) -> Result<String, crate::ApiError> {
        let state = serde_json::from_str(state)
            .map_err(|error| crate::ApiError(format!("invalid camera JSON: {error}")))?;
        Ok(self
            .0
            .set_camera(state)
            .map(|notification| notification.to_string())
            .unwrap_or_default())
    }

    /// The working context (mitcad#4989): the `mitcad://ui-context`
    /// resource, the tab and the sketch editing of the design the client
    /// uses. The notification to send the client when it subscribed and the
    /// context changed; empty otherwise.
    pub fn set_mcp_ui_context(&mut self, state: &str) -> Result<String, crate::ApiError> {
        let state = serde_json::from_str(state)
            .map_err(|error| crate::ApiError(format!("invalid working context JSON: {error}")))?;
        Ok(self
            .0
            .set_ui_context(state)
            .map(|notification| notification.to_string())
            .unwrap_or_default())
    }

    /// What may be disclosed of the open documents' AI assistant content
    /// (mitcad#5776): `{"current", "documents"}`. The notifications to
    /// send the client, one per line; empty when none.
    pub fn set_mcp_disclosure(&mut self, state: &str) -> Result<String, crate::ApiError> {
        let state: Value = serde_json::from_str(state)
            .map_err(|error| crate::ApiError(format!("invalid disclosure JSON: {error}")))?;
        let notifications = self.0.set_disclosure(&state).map_err(crate::ApiError)?;
        Ok(notifications
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n"))
    }

    /// Preferences › AI Assistants › Agents may resolve comments (mitcad#1119).
    pub fn set_mcp_comment_policy(&mut self, may_resolve: bool) {
        self.0.set_may_resolve_comments(may_resolve);
    }

    /// Preferences › AI Assistants › Agents may use my print libraries
    /// (mitcad#2224).
    pub fn set_mcp_print_library_policy(&mut self, allowed: bool) {
        self.0.set_may_use_print_libraries(allowed);
    }

    /// Clicks, keys and dialogs for viewing (mitcad#1735): the application
    /// allows them only in a run started with --mcp-folder.
    pub fn set_mcp_input_tools(&mut self, allowed: bool) {
        self.0.set_input_tools(allowed);
    }

    /// MitCad Cloud available (mitcad#3221): off, cloud_publish_suggest is
    /// neither listed nor accepted.
    pub fn set_mcp_cloud_tools(&mut self, available: bool) {
        self.0.set_cloud_tools(available);
    }
}

/// Validate one model command before the GUI submits it to its worker.
pub fn validate_mcp_command(request: &str) -> Result<(), crate::ApiError> {
    let request = serde_json::from_str(request)
        .map_err(|error| crate::ApiError(format!("invalid MCP command JSON: {error}")))?;
    validate_command(&request).map_err(crate::ApiError)
}

/// Validate one model query before reading the GUI's idle document: the
/// query to run. With `print_libraries` (the live application's
/// preference, mitcad#2224) `library_items` and `print_library` run too,
/// bound to the design's project folder `project` (empty: none).
pub fn validate_mcp_query(
    request: &str,
    print_libraries: bool,
    project: &str,
) -> Result<String, crate::ApiError> {
    let request: Value = serde_json::from_str(request)
        .map_err(|error| crate::ApiError(format!("invalid MCP query JSON: {error}")))?;
    if print_libraries && mitcad_mcp::print_library::query_uses(&request) {
        return mitcad_mcp::print_library::bind_project(&request, project)
            .map(|bound| bound.to_string())
            .map_err(crate::ApiError);
    }
    validate_query(&request).map_err(crate::ApiError)?;
    // The first faces or edges of a body of many (mitcad#7465).
    let mut request = request;
    mitcad_mcp::long_lists::bound(&mut request);
    // The live documents read library parts with the process's resolver.
    library_installed(
        &request,
        mitcad_model::library::link_resolver().as_deref(),
        None,
    )
    .map_err(crate::ApiError)?;
    Ok(request.to_string())
}

/// The name of a checked live query that runs as a model job, off the
/// window's UI thread (mitcad#2540, `mitcad_mcp::query_jobs`); empty for
/// one read inline and for text that is not a query object.
pub fn mcp_query_job(request: &str) -> String {
    serde_json::from_str::<Value>(request)
        .ok()
        .and_then(|request| mitcad_mcp::query_jobs::job_query(&request).map(str::to_owned))
        .unwrap_or_default()
}

/// Whether a command uses the print libraries in a form the live
/// preference permits (mitcad#2224): the application's managers read the
/// libraries again after an agent's call. False for text that is not a
/// command object.
pub fn mcp_uses_print_library(request: &str) -> bool {
    serde_json::from_str::<Value>(request)
        .is_ok_and(|request| mitcad_mcp::print_library::command_uses(&request))
}

fn validate_command(request: &Value) -> Result<(), String> {
    validate_command_with(request, false)
}

/// [`validate_command`], with the print libraries' forms permitted when
/// `print_libraries` (the live application's preference, mitcad#2224):
/// nothing else of the file IO class.
fn validate_command_with(request: &Value, print_libraries: bool) -> Result<(), String> {
    if !request.is_object() {
        return Err("MCP commands must be single JSON objects".to_owned());
    }
    // The form of a command when its name is missing (mitcad#714).
    let kind = string(request, "cmd").map_err(|_| mitcad_mcp::missing_name(request, "cmd"))?;
    // An unfinished feature's (mitcad#7998), while the program hides it.
    if let Some(why) = mitcad_model_api::unfinished::refused_name(kind) {
        return Err(why);
    }
    if print_libraries && mitcad_mcp::print_library::command_uses(request) {
        return Ok(());
    }
    // By the command's class (mitcad#265): the model's own commands only.
    match classes::command_class_with(request) {
        Some(ApiClass::Model) => {}
        Some(ApiClass::FileIo) if classes::file_path_read(request).is_some() => {
            let path = classes::file_path_read(request).unwrap_or_default();
            // Insert Points takes the points' text instead (mitcad#2232).
            if kind == "sketch.import_points" {
                return Err(format!(
                    "command sketch.import_points is not available through MCP with a path: it would read the file {}; give the points as text instead",
                    mitcad_mcp::echoed(&path)
                ));
            }
            // The client's texts, cut (mitcad#935): refusals are logged.
            let (kind, path) = (mitcad_mcp::echoed(kind), mitcad_mcp::echoed(&path));
            return Err(format!(
                "command {kind} is not available through MCP: it would read the file {path}; use embedded image data, stored text outlines or an installed font instead"
            ));
        }
        // A mesh or CAD file comes in through its own tool (mitcad#4405).
        Some(ApiClass::FileIo) if kind == "import_file" => {
            return Err("command import_file is not available through model_command: model_import reads a mesh or CAD file into the design, by path or as its bytes inline".to_owned());
        }
        // A design file, not an installed library's component (mitcad#2691).
        Some(ApiClass::FileIo) if kind == "insert_component" => {
            return Err("command insert_component is not available through MCP with path, base, copy_into_project or parts: it would read a design file; insert a component of a library installed in MitCad with library ({\"id\", \"rev\", \"component\"}) instead".to_owned());
        }
        Some(ApiClass::FileIo) if kind == "replace_component" => {
            return Err("command replace_component is not available through MCP with path or base: it would read a design file; replace with a component of a library installed in MitCad (library: {\"id\", \"rev\", \"component\"}) or with another component of the design (with) instead".to_owned());
        }
        // A part of neither the design nor an installed library
        // (mitcad#7465).
        Some(_)
            if matches!(
                kind,
                "build_place" | "build_connect" | "build_panel" | "build_swap_fasteners"
            ) =>
        {
            return Err(format!(
                "command {kind} is not available through MCP with this part: give part.source, a source of the design, or part.library and part.component, a component of a library installed in MitCad"
            ));
        }
        Some(class) => {
            return Err(format!(
                "command {} is not available through MCP: it is a {} command; use document_save or model_export for output",
                mitcad_mcp::echoed(kind),
                class.name()
            ));
        }
        // With the nearest commands MCP permits (mitcad#714).
        None => return Err(mitcad_mcp::unknown_command(kind, vocabulary())),
    }
    if matches!(kind, "add_feature" | "edit_feature") {
        let definition = object(request, "def")?;
        let feature = string(definition, "type").map_err(|_| {
            "'def' needs 'type', its feature type, for example {\"type\": \"box\", ...}; model_reference without arguments lists the feature types and with feature gives one's fields".to_owned()
        })?;
        if classes::feature_class_with(definition) != ApiClass::Model {
            return Err(format!(
                "feature type {} is not available through MCP",
                mitcad_mcp::echoed(feature)
            ));
        }
        // A type the API lacks, with the nearest ones (mitcad#7465).
        if !vocabulary().features.iter().any(|known| known == feature) {
            return Err(mitcad_mcp::unknown_feature_type(feature, vocabulary()));
        }
    }
    Ok(())
}

/// A selection by geometry in an MCP command (mitcad#1587), which the
/// server turns into names before the command runs: what the stored
/// definition keeps is the names, as the application's own commands write
/// them.
enum Selection<'a> {
    /// A profile picked by a point inside it, `{"sketch": "F1", "point":
    /// [u, v]}` in a `profiles` array.
    Profile { sketch: &'a str, point: &'a Value },
    /// A fillet's or chamfer's `edges` or `faces` given as a filter of the
    /// `edges` or `faces` query (`{"between": ["cylinder", "sphere"]}`).
    Filter {
        body: &'a str,
        kind: &'static str,
        filter: &'a Map<String, Value>,
    },
}

/// Replaces each selection by geometry in a command (an `add_feature` or
/// `edit_feature` definition) with what `resolve` gives for it.
fn replace_selections(
    command: &mut Value,
    resolve: &mut dyn FnMut(Selection<'_>) -> Result<Value, String>,
) -> Result<(), String> {
    let Some(def) = command.get_mut("def").filter(|def| def.is_object()) else {
        return Ok(());
    };
    // Profiles by a point.
    if let Some(Value::Array(profiles)) = def.get_mut("profiles") {
        for profile in profiles.iter_mut() {
            let picked = match (profile.get("sketch"), profile.get("point")) {
                (Some(Value::String(sketch)), Some(point)) if point.is_array() => {
                    Some(resolve(Selection::Profile { sketch, point })?)
                }
                _ => None,
            };
            if let Some(picked) = picked {
                *profile = picked;
            }
        }
    }
    // A fillet's or chamfer's edges and faces by a filter.
    let dressup = matches!(
        def.get("type").and_then(Value::as_str),
        Some("fillet" | "chamfer")
    );
    let Some(body) = def
        .get("body")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .filter(|_| dressup)
    else {
        return Ok(());
    };
    let mut one = |set: &mut Value| -> Result<(), String> {
        for (key, kind) in [("edges", "edges"), ("faces", "faces")] {
            let names = match set.get(key) {
                Some(Value::Object(filter)) => Some(resolve(Selection::Filter {
                    body: &body,
                    kind,
                    filter,
                })?),
                _ => None,
            };
            if let Some(names) = names {
                set[key] = names;
            }
        }
        Ok(())
    };
    one(def)?;
    if let Some(Value::Array(sets)) = def.get_mut("sets") {
        for set in sets.iter_mut().filter(|set| set.is_object()) {
            one(set)?;
        }
    }
    Ok(())
}

impl Document {
    /// A command with its selections by geometry (mitcad#1587) turned into
    /// names on the document as it is now: a profile picked by a point
    /// inside it becomes that region's key, a fillet's or chamfer's
    /// `edges` or `faces` filter the names of the edges or faces the
    /// `edges` or `faces` query finds with it; a new feature's defaults
    /// filled in where MCP's differ from the file's (a new loft's
    /// `tangent_edges` `merge`, mitcad#2162). MCP only: both servers call
    /// it on each entry right before it runs.
    pub fn mcp_resolve_command(&self, request: &str) -> Result<String, crate::ApiError> {
        let mut command: Value = serde_json::from_str(request)
            .map_err(|error| crate::ApiError(format!("invalid MCP command JSON: {error}")))?;
        // A new feature's defaults where the file's keep older designs as
        // they were: a new loft merges its tangent edges (mitcad#2162).
        mitcad_mcp::new_feature_defaults(&mut command);
        let ask = |request: Value| -> Result<Value, String> {
            parse_result(
                &self
                    .query(&request.to_string())
                    .map_err(|e| e.to_string())?,
            )
        };
        replace_selections(&mut command, &mut |selection| match selection {
            Selection::Profile { sketch, point } => {
                let found = ask(json!({"query": "profiles", "sketch": sketch, "point": point}))?;
                match found.as_array().map(Vec::as_slice) {
                    Some([one]) => Ok(json!({"sketch": one["sketch"], "region": one["region"]})),
                    Some([]) | None => Err(format!(
                        "no profile region of {sketch} holds the point {point}; model_query {{\"query\": \"profiles\", \"sketch\": \"{sketch}\"}} gives each region's area and center"
                    )),
                    Some(many) => Err(format!(
                        "{} profile regions of {sketch} hold the point {point}; pick a point inside one of them",
                        many.len()
                    )),
                }
            }
            Selection::Filter { body, kind, filter } => {
                let mut request = filter.clone();
                request.insert("query".to_owned(), json!(kind));
                request.insert("body".to_owned(), json!(body));
                let found = ask(Value::Object(request))
                    .map_err(|error| format!("the {kind} filter {}: {error}", Value::Object(filter.clone())))?;
                let items = found
                    .get(kind)
                    .and_then(Value::as_array)
                    .or_else(|| found.as_array())
                    .cloned()
                    .unwrap_or_default();
                let names: Vec<Value> = items
                    .iter()
                    .filter_map(|item| match kind {
                        "faces" => item["names"].get(0).cloned(),
                        _ => item.get("name").filter(|name| name.is_string()).cloned(),
                    })
                    .collect();
                if names.is_empty() {
                    return Err(format!(
                        "the {kind} filter {} finds no {} of {body}",
                        Value::Object(filter.clone()),
                        &kind[..kind.len() - 1]
                    ));
                }
                Ok(Value::Array(names))
            }
        })
        .map_err(crate::ApiError)?;
        Ok(command.to_string())
    }

    /// A `model_command` result whose added or edited fillets or chamfers
    /// fail, with which of their edges (or faces) fail alone (mitcad#1587):
    /// each is tried on its own in a preview, and the failed feature's
    /// `error` says which fail and how many succeed, its entry lists them
    /// in `alone`. MCP only; the application's own error text is
    /// unchanged. A result without such a feature comes back as it was, and
    /// so does one whose tries were not all made (mitcad#7909): the geometry
    /// kernel gave the fillet or an edge's try up at its time limit, or the
    /// request, which had taken `spent_ms` before, spent [`ALONE_BUDGET`].
    pub fn mcp_diagnose_dressups(
        &mut self,
        result: &str,
        spent_ms: u64,
    ) -> Result<String, crate::ApiError> {
        let mut value: Value = serde_json::from_str(result)
            .map_err(|error| crate::ApiError(format!("invalid MCP result JSON: {error}")))?;
        let failed: Vec<String> = value
            .pointer("/result/failed_features")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|f| f["edited"] == true)
            .filter(|f| {
                !f["error"]
                    .as_str()
                    .is_some_and(mitcad_model::abandon::says_time_limit)
            })
            .filter_map(|f| f["uid"].as_str().map(str::to_owned))
            .collect();
        let mut time = AloneTime {
            before: Duration::from_millis(spent_ms),
            start: Instant::now(),
            previewed: false,
        };
        let mut found = Vec::new();
        let mut refused = None;
        for uid in failed {
            match self.dressup_alone(&uid, &mut time) {
                Ok(Some(alone)) => found.push((uid, alone)),
                Ok(None) => {}
                Err(error) => {
                    refused = Some(error);
                    break;
                }
            }
        }
        // (However the tries ended.)
        if time.previewed {
            self.clear_preview();
        }
        if let Some(error) = refused {
            return Err(error);
        }
        if found.is_empty() {
            return Ok(result.to_owned());
        }
        if let Some(entries) = value
            .pointer_mut("/result/failed_features")
            .and_then(Value::as_array_mut)
        {
            for entry in entries.iter_mut() {
                let Some((_, alone)) = found
                    .iter()
                    .find(|(uid, _)| entry["uid"].as_str() == Some(uid.as_str()))
                else {
                    continue;
                };
                let fail = alone["fail"].as_array().map_or(0, Vec::len);
                let succeed = alone["succeed"].as_u64().unwrap_or_default();
                let said = if fail == 0 {
                    format!(
                        "; tried one at a time, each of its {succeed} edges or faces succeeds alone: they fail together"
                    )
                } else {
                    let names: Vec<&str> = alone["fail"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    format!(
                        "; tried one at a time, {fail} of its {} edges or faces fail alone ({}) and the other {succeed} succeed",
                        fail as u64 + succeed,
                        names.join(", ")
                    )
                };
                let error = entry["error"].as_str().unwrap_or_default().to_owned();
                entry["error"] = json!(format!("{error}{said}"));
                entry["alone"] = alone.clone();
            }
        }
        Ok(value.to_string())
    }

    /// Which edges (or faces) of a failed fillet or chamfer fail alone:
    /// `{"fail": [names], "succeed": count}`, or None for another feature,
    /// one with fewer than two or more than [`MAX_ALONE`] of them, one that
    /// is the same fillet with any one of them
    /// ([`Self::same_fillet_of_any_edge`]), and one whose tries were not all
    /// made in `time` or within the kernel's limit.
    fn dressup_alone(
        &mut self,
        uid: &str,
        time: &mut AloneTime,
    ) -> Result<Option<Value>, crate::ApiError> {
        if time.is_spent() {
            return Ok(None);
        }
        let feature: Value = serde_json::from_str(
            &self.query(&json!({"query": "feature", "uid": uid}).to_string())?,
        )
        .map_err(|error| crate::ApiError(error.to_string()))?;
        let def = feature.get("def").cloned().unwrap_or(Value::Null);
        if !matches!(def["type"].as_str(), Some("fillet" | "chamfer")) {
            return Ok(None);
        }
        // Each selected item: (set index, or None for the short form; key;
        // name).
        let mut items: Vec<(Option<usize>, &str, String)> = Vec::new();
        for key in ["edges", "faces"] {
            for name in def[key].as_array().into_iter().flatten() {
                if let Some(name) = name.as_str() {
                    items.push((None, key, name.to_owned()));
                }
            }
        }
        for (s, set) in def["sets"].as_array().into_iter().flatten().enumerate() {
            for key in ["edges", "faces"] {
                for name in set[key].as_array().into_iter().flatten() {
                    if let Some(name) = name.as_str() {
                        items.push((Some(s), key, name.to_owned()));
                    }
                }
            }
        }
        if items.len() < 2 || items.len() > MAX_ALONE || self.same_fillet_of_any_edge(uid) {
            return Ok(None);
        }
        let mut fail = Vec::new();
        let mut succeed = 0u64;
        for (set, key, name) in &items {
            if time.is_spent() {
                return Ok(None);
            }
            let mut alone = def.clone();
            for other in ["edges", "faces"] {
                if let Some(object) = alone.as_object_mut() {
                    object.remove(other);
                }
            }
            match set {
                None => {
                    alone[*key] = json!([name]);
                    if let Some(object) = alone.as_object_mut() {
                        object.remove("sets");
                    }
                }
                Some(s) => {
                    let mut one = def["sets"][*s].clone();
                    for other in ["edges", "faces"] {
                        if let Some(object) = one.as_object_mut() {
                            object.remove(other);
                        }
                    }
                    one[*key] = json!([name]);
                    alone["sets"] = json!([one]);
                }
            }
            time.previewed = true;
            let preview =
                self.preview(&json!({"cmd": "edit_feature", "uid": uid, "def": alone}).to_string());
            // (Given up, not tried to its end.)
            let gave_up = match &preview {
                Ok(answer) => mitcad_model::abandon::says_time_limit(answer),
                Err(error) => mitcad_model::abandon::says_time_limit(&error.to_string()),
            };
            if gave_up {
                return Ok(None);
            }
            let ok = preview
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                .is_some_and(|answer| answer["status"] == "ok");
            if ok {
                succeed += 1;
            } else {
                fail.push(name.clone());
            }
        }
        Ok(Some(json!({"fail": fail, "succeed": succeed})))
    }

    /// Whether each edge of the fillet `uid`, picked alone, asks for the
    /// fillet that failed (mitcad#7909): one set of constant size whose
    /// tangent chain takes them all from any of them, as the geometry
    /// kernel's contour does. Trying them one at a time would build it again
    /// for each and tell nothing. False where that cannot be told.
    fn same_fillet_of_any_edge(&self, uid: &str) -> bool {
        let Ok(uid) = uid.parse::<FeatureUid>() else {
            return false;
        };
        let Some(FeatureDef::Fillet(def)) = self.0.feature(uid).map(|entry| &entry.def) else {
            return false;
        };
        let [set] = def.sets.as_slice() else {
            return false;
        };
        // (The other sizes and shapes follow the kernel's chain alone.)
        let follows_chain = set.tangent_chain
            && matches!(
                set.size,
                FilletSizeDef::Constant { .. } | FilletSizeDef::ChordLength { .. }
            )
            && set.continuity == Continuity::Tangent
            && set.tangency_weight.is_none();
        let edges_alone = set.faces.is_empty() && !set.all_edges && set.optional().is_empty();
        follows_chain
            && edges_alone
            && self.0.body_before(uid, def.body).is_some_and(|body| {
                self.0
                    .kernel()
                    .one_fillet_contour(body, &set.edges)
                    .unwrap_or(false)
            })
    }

    /// Audit the actual parsed model before any MCP-open recompute.
    pub fn validate_mcp_features(&self) -> Result<(), crate::ApiError> {
        for feature in self.0.features() {
            if classes::feature_class_of(&feature.def) != ApiClass::Model {
                return Err(crate::ApiError(format!(
                    "feature type {} is not available through MCP: remove its font file metadata or use an installed font",
                    feature.def.type_name()
                )));
            }
        }
        Ok(())
    }

    /// The live document can already hold a text whose stored font file
    /// would be read again by an otherwise model-only edit. The command to
    /// run: with `print_libraries` (the live application's preference,
    /// mitcad#2224) the print libraries' commands and library forms run
    /// too, bound to the design's project folder `project` (empty: none).
    /// `import_print_profile` and `import_slicer_presets` into the design
    /// pass (mitcad#4404): the application adds its folders for designs
    /// to them, from which alone they read (`Document::command`).
    pub fn validate_mcp_document_command(
        &self,
        request: &str,
        print_libraries: bool,
        project: &str,
    ) -> Result<String, crate::ApiError> {
        let request: Value = serde_json::from_str(request)
            .map_err(|error| crate::ApiError(format!("invalid MCP command JSON: {error}")))?;
        if print_import::is_print_import(&request) {
            validate_live_print_import(&request).map_err(crate::ApiError)?;
            // It edits no feature: the design's stored fonts are checked as
            // for a recompute, as the headless server checks them.
            opened_document_validation(&self.0, &json!({"cmd": "recompute"}))?;
            return Ok(request.to_string());
        }
        validate_command_with(&request, print_libraries).map_err(crate::ApiError)?;
        if print_libraries && mitcad_mcp::print_library::command_uses(&request) {
            // It edits no feature: the design's stored fonts are checked as
            // for a recompute.
            opened_document_validation(&self.0, &json!({"cmd": "recompute"}))?;
            return mitcad_mcp::print_library::bind_project(&request, project)
                .map(|bound| bound.to_string())
                .map_err(crate::ApiError);
        }
        opened_document_validation(&self.0, &request)?;
        Ok(request.to_string())
    }
}

fn opened_document_validation(document: &Model, request: &Value) -> Result<(), crate::ApiError> {
    if classes::command_class_in(document, request) != Some(ApiClass::Model) {
        return Err(crate::ApiError("command is not available through MCP: it would read a stored font file; use an installed font or stored outlines".to_owned()));
    }
    // A library part is read only from the libraries on this computer
    // (mitcad#2691): MCP cannot fetch one.
    library_installed(request, document.link_resolver().as_deref(), Some(document))
        .map_err(crate::ApiError)
}

/// MCP's refusal of a library part that is not on this computer
/// (mitcad#2691), the library as the client named it; a subscriber
/// library's names the subscription (`needs`) that getting it takes
/// (mitcad#6093).
fn not_installed(library: &str, needs: Option<&str>) -> String {
    let library = mitcad_mcp::echoed(library);
    match needs {
        Some(needs) => format!(
            "the library {library} is not installed: install it in MitCad first, which needs \
             {needs}; the versions on this computer work without one"
        ),
        None => format!("the library {library} is not installed: install it in MitCad first"),
    }
}

/// A library part a call reads is installed in `resolver`'s libraries
/// (mitcad#2691); a call that reads none passes.
fn library_installed(
    request: &Value,
    resolver: Option<&dyn mitcad_model::LinkResolver>,
    document: Option<&Model>,
) -> Result<(), String> {
    match classes::uninstalled_library(resolver, request) {
        Some(library) => Err(not_installed(
            &library,
            classes::subscription_needed(resolver, document, request),
        )),
        None => Ok(()),
    }
}

fn validate_query(request: &Value) -> Result<(), String> {
    if !request.is_object() {
        return Err("MCP queries must be single JSON objects".to_owned());
    }
    let kind = string(request, "query").map_err(|_| mitcad_mcp::missing_name(request, "query"))?;
    // An unfinished feature's (mitcad#7998), while the program hides it.
    if let Some(why) = mitcad_model_api::unfinished::refused_name(kind) {
        return Err(why);
    }
    // A name the API lacks, with the nearest MCP permits (mitcad#714).
    if classes::query_class(kind).is_none() {
        return Err(mitcad_mcp::unknown_query(kind, vocabulary()));
    }
    // By the query's class in its form (mitcad#265: a library's part, not
    // a design file, mitcad#2691); the result store's files are not read
    // either.
    if classes::query_class_with(request) != Some(ApiClass::Model)
        || (kind == "cache" && request["disk"].as_bool() == Some(true))
    {
        return Err(format!(
            "query {} is not available through MCP",
            mitcad_mcp::echoed(kind)
        ));
    }
    Ok(())
}

struct OpenDocument {
    document: Box<Document>,
    path: Option<PathBuf>,
}

struct CadBackend {
    workspace: Workspace,
    read_only: bool,
    documents: BTreeMap<String, OpenDocument>,
    next_document: u64,
    /// model_render's quality "raytrace" (mitcad#1489, mcp/raytrace.rs);
    /// null: refused with render_worker_missing.
    raytracer: cxx::UniquePtr<crate::ffi::McpRaytracer>,
}

impl CadBackend {
    fn new(workspace: &str, read_only: bool) -> Result<Self, String> {
        Ok(Self {
            workspace: Workspace::new(workspace)?,
            read_only,
            documents: BTreeMap::new(),
            next_document: 1,
            raytracer: cxx::UniquePtr::null(),
        })
    }

    fn require_writable(&self) -> Result<(), String> {
        if self.read_only {
            Err("this MCP server is read-only".to_owned())
        } else {
            Ok(())
        }
    }

    fn document(&self, id: &str) -> Result<&OpenDocument, String> {
        self.documents
            .get(id)
            .ok_or_else(|| format!("no open document {id}"))
    }

    fn document_mut(&mut self, id: &str) -> Result<&mut OpenDocument, String> {
        self.documents
            .get_mut(id)
            .ok_or_else(|| format!("no open document {id}"))
    }

    /// Opens `document` under a new handle. `failed` is the opening
    /// recompute's `failed_features`: listed, not an error (mitcad#401).
    fn insert(
        &mut self,
        document: Box<Document>,
        path: Option<PathBuf>,
        failed: Value,
    ) -> Result<ToolResult, String> {
        if self.documents.len() >= MAX_DOCUMENTS {
            return Err(format!(
                "at most {MAX_DOCUMENTS} documents may be open; close one first"
            ));
        }
        let id = format!("D{}", self.next_document);
        self.next_document = self
            .next_document
            .checked_add(1)
            .ok_or_else(|| "document handle space is exhausted".to_owned())?;
        let mut value = snapshot(&document)?;
        value["document"] = json!(id);
        value["path"] = json!(path.as_ref().map(|p| p.to_string_lossy().into_owned()));
        value["applied"] = json!(true);
        value["failed_features"] = if failed.is_array() { failed } else { json!([]) };
        self.documents.insert(id, OpenDocument { document, path });
        success(value)
    }

    /// A SolidCraft design (mitcad#450) imported with its history into a
    /// new document, which has no path until it is saved.
    fn open_solidcraft(&mut self, path: &Path) -> Result<ToolResult, String> {
        // Within the limit before the import reads it.
        read_bounded(path, MAX_DOCUMENT_BYTES).map_err(|e| e.to_string())?;
        // A command the memory guard refuses here is the open's.
        let _opening = OpeningDesign::begin();
        let mut document = crate::new_document();
        document
            .0
            .import_solidcraft_command(json!({"path": path.to_string_lossy()}))
            .map_err(|e| e.to_string())?;
        let recomputed = parse_result(
            &document
                .command(r#"{"cmd":"recompute"}"#)
                .map_err(|e| e.to_string())?,
        )?;
        self.insert(document, None, recomputed["failed_features"].clone())
    }

    fn open(&mut self, path: &str) -> Result<ToolResult, String> {
        if self.documents.len() >= MAX_DOCUMENTS {
            return Err(format!(
                "at most {MAX_DOCUMENTS} documents may be open; close one first"
            ));
        }
        let path = self.workspace.read_path(path)?;
        // A SolidCraft design: `.sc` (refused unless its format key is
        // SolidCraft's, mitcad#1622), `.solidcraft` or `.solvecraft`.
        if mitcad_import::solidcraft::has_design_extension(&path) {
            return self.open_solidcraft(&path);
        }
        require_extension(&path, "mitcad")?;
        let bytes = read_bounded(&path, MAX_DOCUMENT_BYTES).map_err(|e| e.to_string())?;
        let text =
            String::from_utf8(bytes).map_err(|e| format!("design file is not UTF-8: {e}"))?;
        // The model's ordinary load_design also reads what the user
        // isolated and finds projects above the workspace. Use only this
        // explicit, read-only store, never refresh links on opening.
        let project = self.workspace.project_for(&path)?;
        let model = match project {
            Some(project) => {
                let store = ConfinedStore {
                    workspace: &self.workspace,
                    project,
                };
                // Preflight every reference: model resolution otherwise
                // turns an IO refusal into an ordinary load warning.
                for hash in mitcad_model::file::brep_references(&text).map_err(|e| e.to_string())? {
                    store.get(&hash).map_err(|e| e.to_string())?;
                }
                mitcad_ffi_commands::from_json_in(&text, &store)
            }
            None => mitcad_ffi_commands::from_json(&text),
        }
        .map_err(|e| e.to_string())?;
        // Apply the same evaluator audit to loaded files as to newly
        // added definitions. Existing links remain stored metadata and
        // their embedded base bodies; none are refreshed here.
        for feature in model.features() {
            if classes::feature_class_of(&feature.def) != ApiClass::Model {
                return Err(format!(
                    "feature type {} is not available through MCP",
                    feature.def.type_name()
                ));
            }
        }
        let mut document = Document::boxed(model);
        // A refusal of the memory guard says that the open ran out of
        // memory (mitcad#7468).
        let _opening = OpeningDesign::begin();
        let recomputed = parse_result(
            &document
                .command(r#"{"cmd":"recompute"}"#)
                .map_err(|e| e.to_string())?,
        )?;
        document
            .command(r#"{"cmd":"mark_saved"}"#)
            .map_err(|e| e.to_string())?;
        self.insert(document, Some(path), recomputed["failed_features"].clone())
    }
}

impl CadBackend {
    /// A document's AI assistant content as the headless server may
    /// disclose it (mitcad#5776): the user's approvals on this computer
    /// (`mitcad_mcp::agent_content::default_store_path`), read at each
    /// answer, so that an approval or a revocation made meanwhile counts.
    /// A design without a file approves nothing: its source lives only in
    /// the application. Without a readable store nothing is approved.
    fn headless_agent_content(
        &self,
        document: &str,
    ) -> (Option<mitcad_mcp::Disclosure>, Option<Value>) {
        use mitcad_mcp::agent_content::{self, ApprovalStore};
        let Ok(opened) = self.document(document) else {
            return (None, None);
        };
        let comments = query(&opened.document, "comments").ok();
        let Some(path) = opened.path.as_deref() else {
            return (None, comments);
        };
        let store = agent_content::default_store_path()
            .and_then(|store| ApprovalStore::load(&store).ok())
            .unwrap_or_default();
        let project = self.workspace.project_for(path).ok().flatten();
        let disclosure = crate::agent_content::file_disclosure(
            &store,
            document,
            path,
            project.as_deref(),
            opened.document.0.design_instructions(),
        );
        (Some(disclosure), comments)
    }
}

impl Backend for CadBackend {
    fn agent_content(&mut self, document: &str) -> (Option<mitcad_mcp::Disclosure>, Option<Value>) {
        self.headless_agent_content(document)
    }

    fn vocabulary(&self) -> Vocabulary {
        let mut names = vocabulary().clone();
        names.commands.extend([
            "import_print_profile".to_owned(),
            "import_slicer_presets".to_owned(),
        ]);
        names.commands.sort();
        names
    }

    fn call(&mut self, name: &str, arguments: &Value) -> Result<ToolResult, String> {
        match name {
            "document_create" => {
                self.require_writable()?;
                // A new design as File > New makes it (mitcad#220).
                self.insert(crate::new_design_document(), None, json!([]))
            }
            "document_open" => self.open(string(arguments, "path")?),
            "document_list" => {
                let documents = self
                    .documents
                    .iter()
                    .map(|(id, opened)| {
                        Ok(json!({"document": id,
                            "path": opened.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                            "state": query(&opened.document, "document")?}))
                    })
                    .collect::<Result<Vec<_>, String>>()?;
                success(json!({"documents": documents}))
            }
            "document_close" => {
                let id = string(arguments, "document")?;
                let opened = self.document(id)?;
                let modified = query(&opened.document, "document")?["modified"]
                    .as_bool()
                    .unwrap_or(true);
                if modified && !boolean(arguments, "discard", false)? {
                    return Err(
                        "document has unsaved changes; save it or set discard to true".to_owned(),
                    );
                }
                self.documents.remove(id);
                success(json!({"document": id, "closed": true}))
            }
            "model_query" => {
                let id = string(arguments, "document")?;
                let mut request = object(arguments, "query")?.clone();
                validate_query(&request)?;
                mitcad_mcp::long_lists::bound(&mut request);
                let opened = self.document(id)?;
                library_installed(
                    &request,
                    opened.document.0.link_resolver().as_deref(),
                    Some(&opened.document.0),
                )?;
                let result = opened
                    .document
                    .query(&request.to_string())
                    .map_err(|e| e.to_string())?;
                success(json!({"document": id, "result": parse_result(&result)?}))
            }
            "model_command" => {
                self.require_writable()?;
                let id = string(arguments, "document")?;
                let mode = TimelineMode::of(arguments)?;
                let hints = mitcad_mcp::command_hints_enabled(arguments)?;
                let array = arguments["command"].is_array();
                let entries = command_entries(arguments)?;
                // Names and references between the entries (mitcad#1897),
                // checked before any entry runs. A print import reads its
                // sources before the array runs: it takes no references.
                let checked = mitcad_mcp::check_refs(&entries).and_then(|()| {
                    match entries.iter().position(|entry| {
                        print_import::is_print_import(entry) && mitcad_mcp::has_refs(entry)
                    }) {
                        Some(i) => Err((
                            i,
                            "a print import reads its sources before the array runs, so it \
                             takes no references"
                                .to_owned(),
                        )),
                        None => Ok(()),
                    }
                });
                if let Err((i, error)) = checked {
                    if !array {
                        return Err(error);
                    }
                    return Ok(refused_entry(id, i, &error, 0));
                }
                // Preparation is read-only, but its allocations need the same
                // memory guard as applying commands. One budget covers every
                // source and expanded preset in this call, including arrays.
                let workspace = &self.workspace;
                let opened = self
                    .documents
                    .get_mut(id)
                    .ok_or_else(|| format!("no open document {id}"))?;
                let mut refused_at = 0;
                let mut prepare = |document: &mut Model| {
                    let mut budget =
                        print_import::PreparationBudget::new(document.monitor().cloned());
                    let mut prepared = Vec::with_capacity(entries.len());
                    let mut commands = Vec::with_capacity(entries.len());
                    for (i, entry) in entries.iter().enumerate() {
                        refused_at = i;
                        budget.check().map_err(crate::ApiError)?;
                        let (command, reader) = if print_import::is_print_import(entry) {
                            workspace
                                .prepare_print_import(entry, &mut budget)
                                .map(|(command, reader)| (command, Some(reader)))
                        } else {
                            validate_command(entry).map(|()| ((*entry).clone(), None))
                        }
                        .map_err(crate::ApiError)?;
                        // The shared state transition can settle bindings even
                        // for profile edits. Keep the ordinary stale-font guard.
                        let validation = if reader.is_some() {
                            json!({"cmd":"recompute"})
                        } else {
                            command.clone()
                        };
                        opened_document_validation(document, &validation)?;
                        commands.push(command);
                        prepared.push(reader);
                    }
                    budget.check().map_err(crate::ApiError)?;
                    Ok((commands, prepared))
                };
                let checked = if entries
                    .iter()
                    .any(|entry| print_import::is_print_import(entry))
                {
                    opened.document.guarded_model_action(prepare)
                } else {
                    // Undo/redo must remain available under memory pressure.
                    prepare(&mut opened.document.0)
                };
                let (commands, prepared) = match checked {
                    Ok(prepared) => prepared,
                    Err(error) if !array => return Err(error.to_string()),
                    Err(error) => return Ok(refused_entry(id, refused_at, &error.to_string(), 0)),
                };
                let entries: Vec<_> = commands.iter().collect();
                run_commands(
                    id,
                    &mut opened.document,
                    &entries,
                    &prepared,
                    array,
                    mode,
                    hints,
                )
            }
            "document_save" => {
                self.require_writable()?;
                let id = string(arguments, "document")?;
                let overwrite = boolean(arguments, "overwrite", false)?;
                let export = boolean(arguments, "export_on_save", false)?;
                let path = self
                    .workspace
                    .write_path(string(arguments, "path")?, overwrite)?;
                require_extension(&path, "mitcad")?;
                let opened = self.document_mut(id)?;
                if !mitcad_model::file::brep_references(&opened.document.to_json())
                    .map_err(|e| e.to_string())?
                    .is_empty()
                {
                    return Err("document has unresolved B-rep references and cannot be saved as a single file".to_owned());
                }
                // The process's guard right before the file is replaced
                // (mitcad-cli mcp: a design open in a running MitCad is
                // left to the person there, mitcad#5703).
                mitcad_model::file::check_design_write(&path)?;
                // Over a design file, its parameters' numbers are not given
                // again (mitcad#6878).
                save_single(&path, &opened.document.0.to_json_over(&path))
                    .map_err(|e| e.to_string())?;
                opened
                    .document
                    .command(r#"{"cmd":"mark_saved"}"#)
                    .map_err(|e| e.to_string())?;
                opened.path = Some(path.clone());
                let mut saved = json!({"document": id, "path": path,
                    "state": query(&opened.document, "document")?});
                if export {
                    // The design is saved whatever becomes of its files.
                    saved["exported"] = export_saved(&mut opened.document, &path, overwrite)
                        .unwrap_or_else(|error| json!({"error": error}));
                }
                success(saved)
            }
            "model_export" => {
                self.require_writable()?;
                let id = string(arguments, "document")?;
                // Existing files only with overwrite (mitcad#1569), each
                // output checked before any is written.
                let overwrite = boolean(arguments, "overwrite", false)?;
                let path = self.export_path(string(arguments, "path")?, overwrite)?;
                let plan = export_plan(arguments, &path)?;
                // A URDF package's folder beside the path (mitcad#2100).
                urdf_folder(arguments, &path, overwrite)?;
                for extra in &plan.extra {
                    self.export_path(path_text(extra)?, overwrite)?;
                }
                let opened = self.document(id)?;
                // A file per print plate beside the path (mitcad#1490).
                for output in plate_outputs(&opened.document, &plan.command) {
                    self.export_path(path_text(&output)?, overwrite)?;
                }
                // A drawing's title block names the design by its file;
                // USDZ texture paths are relative to the design's folder.
                let title = opened
                    .path
                    .as_deref()
                    .and_then(|p| p.file_stem())
                    .and_then(|s| s.to_str())
                    .unwrap_or("Untitled")
                    .to_owned();
                let folder = match opened.path.as_deref().and_then(|p| p.parent()) {
                    Some(folder) => Some(path_text(folder)?.to_owned()),
                    None => None,
                };
                let mut command = plan.command;
                prepare_export(&opened.document, &mut command, &title, folder.as_deref())?;
                if command["cmd"] == "export_drawing" {
                    // A page of the Notebook on it that waits for the user's
                    // review is not written to a file (mitcad#8137).
                    if let Some(drawing) = command["drawing"].as_str() {
                        let shown = crate::agent_content::answer(
                            &opened.document,
                            &json!({"query": "notebook_pieces", "drawing": drawing}),
                        )?;
                        let (disclosure, _) = self.headless_agent_content(id);
                        if !mitcad_mcp::agent_content::all_approved(&shown, disclosure.as_ref()) {
                            return Err(mitcad_mcp::agent_content::DRAWING_WITHHELD.to_owned());
                        }
                    }
                    let result = mitcad_ffi_commands::export_drawing_checked(
                        &opened.document.0,
                        &command.to_string(),
                        &|output| self.export_path(output, overwrite).map(|_| ()),
                    )
                    .map_err(|e| e.to_string())?;
                    return success(json!({"document": id, "path": path, "result": result}));
                }
                // A URDF package's files are known once the export has
                // prepared them: each checked before the first is written
                // (mitcad#6158).
                if is_package_export(&command) {
                    let workspace = &self.workspace;
                    let opened = self
                        .documents
                        .get_mut(id)
                        .ok_or_else(|| format!("no open document {id}"))?;
                    let result = opened
                        .document
                        .package_export(&command, workspace, overwrite)
                        .map_err(|e| e.to_string())?;
                    return success(json!({"document": id, "path": path, "result": result}));
                }
                let opened = self.document_mut(id)?;
                let result = opened
                    .document
                    .command(&command.to_string())
                    .map_err(|e| e.to_string())?;
                success(json!({"document": id, "path": path, "result": parse_result(&result)?}))
            }
            // A circuit board linked from its file in the workspace
            // (mitcad#2648): its 3D models read only from the workspace.
            "model_insert_board" => {
                self.require_writable()?;
                let id = string(arguments, "document")?;
                let path = self.workspace.read_path(string(arguments, "path")?)?;
                require_extension(&path, "kicad_pcb")?;
                let mut command = json!({
                    "cmd": "insert_board",
                    "path": path_text(&path)?,
                    "model_folders": [path_text(self.workspace.root())?],
                });
                for field in [
                    "holes",
                    "copper",
                    "silkscreen",
                    "stand_ins",
                    "bom_excluded",
                    "name",
                ] {
                    if let Some(value) = arguments.get(field) {
                        command[field] = value.clone();
                    }
                }
                let opened = self.document_mut(id)?;
                let result = opened
                    .document
                    .command(&command.to_string())
                    .map_err(|e| e.to_string())?;
                success(json!({"document": id, "path": path, "result": parse_result(&result)?}))
            }
            // A mesh or CAD file from the workspace or inline (mitcad#4405).
            "model_import" => self.import(arguments),
            // The ray-traced picture (mitcad#1489), before the fast mode.
            "model_render" if raytrace::wanted(arguments) => self.raytrace(arguments),
            // A preview image (mitcad#1486): read-only, a file only when
            // writable.
            "model_render" => self.render(arguments),
            _ => Err(format!("unknown tool {name}")),
        }
    }
}

impl CadBackend {
    /// A file `model_export` writes (mitcad#689): a new file in the
    /// workspace, or with `overwrite` an existing regular file there
    /// (mitcad#1569), as `document_save`'s path.
    fn export_path(&self, path: &str, overwrite: bool) -> Result<PathBuf, String> {
        self.workspace.write_path(path, overwrite).map_err(|e| {
            e.replace(
                "document_save requires overwrite",
                "model_export requires overwrite",
            )
        })
    }

    /// `model_render` (mitcad#1486, docs/mcp.md "Preview images"): the
    /// picture as an image (`image_base64`, which the protocol turns into
    /// an image block), the camera, timing and warnings.
    fn render(&self, arguments: &Value) -> Result<ToolResult, String> {
        let id = string(arguments, "document")?;
        let path = match arguments.get("path").and_then(Value::as_str) {
            Some(path) => {
                self.require_writable()
                    .map_err(|e| format!("{e}: model_render cannot write path"))?;
                let overwrite = boolean(arguments, "overwrite", false)?;
                let path = self.workspace.write_path(path, overwrite).map_err(|e| {
                    e.replace(
                        "document_save requires overwrite",
                        "model_render requires overwrite",
                    )
                })?;
                require_extension(&path, render::extension(arguments))?;
                Some(path)
            }
            None => None,
        };
        let opened = self.document(id)?;
        render::answer(&opened.document.0, id, arguments, path.as_deref())
    }
}

/// The commands of a `model_command` call: its object, or each of its
/// array (mitcad#689). Undo and redo run alone.
fn command_entries(arguments: &Value) -> Result<Vec<&Value>, String> {
    match &arguments["command"] {
        Value::Array(entries) => {
            if entries.is_empty() {
                return Err("'command' must not be an empty array".to_owned());
            }
            for (i, entry) in entries.iter().enumerate() {
                if !entry.is_object() {
                    return Err(format!("commands[{i}] must be a JSON object"));
                }
                if entries.len() > 1 && matches!(entry["cmd"].as_str(), Some("undo" | "redo")) {
                    return Err(format!(
                        "commands[{i}]: undo and redo run alone, not in a command array"
                    ));
                }
            }
            Ok(entries.iter().collect())
        }
        command if command.is_object() => Ok(vec![command]),
        _ => Err("'command' must be an object or an array of objects".to_owned()),
    }
}

/// The document as a `model_command` result compares it, before the
/// command or `after` it (`mitcad_mcp::snapshot_queries`).
fn command_snapshot(
    document: &Document,
    after: bool,
    before: Option<&Value>,
) -> Result<Value, String> {
    let mut snapshot = Map::new();
    for (key, request) in mitcad_mcp::snapshot_queries(after, before) {
        let answer = document.query(&request).map_err(|e| e.to_string())?;
        snapshot.insert(key.to_owned(), parse_result(&answer)?);
    }
    Ok(Value::Object(snapshot))
}

fn undo_depth(document: &Document) -> Result<u64, String> {
    Ok(query(document, "document")?["undo_depth"]
        .as_u64()
        .unwrap_or_default())
}

/// Undoes the steps after `depth` (a refused array entry, mitcad#689),
/// kept for no redo; how many.
fn undo_to(document: &mut Document, depth: u64) -> Result<usize, String> {
    let mut undone = 0;
    loop {
        let now = undo_depth(document)?;
        if now <= depth {
            return Ok(undone);
        }
        document
            .command(r#"{"cmd":"undo","keep_redo":false}"#)
            .map_err(|e| e.to_string())?;
        undone += 1;
        if undo_depth(document)? >= now {
            return Err("an entry of the array could not be undone".to_owned());
        }
    }
}

/// The error result of an array whose entry `i` was refused (mitcad#689):
/// nothing of it stays, `undone` steps of the entries before it undone.
fn refused_entry(id: &str, i: usize, error: &str, undone: usize) -> ToolResult {
    ToolResult {
        value: json!({
            "document": id,
            "applied": false,
            "error": format!("commands[{i}]: {error}; the {undone} step(s) of the entries before it were undone"),
            "entry": i,
            "undone": undone,
        }),
        is_error: true,
    }
}

/// Runs a `model_command`'s commands in order (mitcad#689): an array
/// stops at the first refused entry, whose earlier entries are undone, or
/// after the first entry whose added or edited feature fails, and its steps
/// become one undo step. Its entries that only set parameters are set with
/// one rebuild where they can be (mitcad#7909,
/// [`mitcad_mcp::parameter_run`]). The result holds the document by `mode`.
fn run_commands(
    id: &str,
    document: &mut Document,
    entries: &[&Value],
    prepared: &[Option<print_import::PreparedPrintImport>],
    array: bool,
    mode: TimelineMode,
    hints: bool,
) -> Result<ToolResult, String> {
    let began = Instant::now();
    let before = if mode.needs_before() {
        Some(command_snapshot(document, false, None)?)
    } else if hints {
        Some(json!({"timeline": query(document, "timeline")?}))
    } else {
        None
    };
    let depth = undo_depth(document)?;
    let mut results = Vec::with_capacity(entries.len());
    let mut times = Vec::new();
    let mut stopped = None;
    // The entries as they ran, their references replaced (mitcad#1897).
    let mut resolved_entries: Vec<Value> = Vec::with_capacity(entries.len());
    // The entries before this one were asked about as a run already.
    let mut one_by_one = 0;
    for (i, entry) in entries.iter().enumerate() {
        if i < results.len() {
            continue; // set with the run before it
        }
        if array
            && i >= one_by_one
            && let Some((count, command)) = mitcad_mcp::parameter_run(entries, i)
        {
            let text = match document.command(&command.to_string()) {
                Ok(text) => text,
                Err(error) => {
                    // (Stopped in the rebuild, which follows the last.)
                    let undone = undo_to(document, depth)?;
                    return Ok(refused_entry(id, i + count - 1, &error.to_string(), undone));
                }
            };
            let answer = parse_result(&text)?;
            if let Some(own) = mitcad_mcp::parameter_run_results(&answer) {
                if mitcad_mcp::recomputed(&answer) {
                    times.push(query(document, "recompute_times")?);
                }
                for k in i..i + count {
                    resolved_entries.push(mitcad_mcp::resolve_entry(entries, k, &results)?);
                }
                results.extend(own);
                continue;
            }
            one_by_one = i + count;
        }
        // References to the results of the entries before it
        // (mitcad#1897), checked again as the command they make.
        let resolved = mitcad_mcp::resolve_entry(entries, i, &results).and_then(|resolved| {
            if mitcad_mcp::has_refs(entry) {
                validate_command(&resolved)?;
                opened_document_validation(&document.0, &resolved).map_err(|e| e.to_string())?;
            }
            Ok(resolved)
        });
        let resolved = match resolved {
            Ok(resolved) => resolved,
            Err(error) if !array => return Err(error),
            Err(error) => {
                let undone = undo_to(document, depth)?;
                return Ok(refused_entry(id, i, &error, undone));
            }
        };
        // Selections by geometry become names on the document as the
        // entries before left it (mitcad#1587); a print import reads the
        // source prepared for it (mitcad#1570).
        let ran = document
            .mcp_resolve_command(&resolved.to_string())
            .and_then(|command| match &prepared[i] {
                Some(reader) => document.guarded_model_action(|doc| {
                    if let Some(reason) = doc.monitor().and_then(|monitor| monitor.cancel_reason())
                    {
                        return Err(crate::ApiError(reason));
                    }
                    mitcad_ffi_commands::command_with_print_reader(doc, &command, reader)
                }),
                None => document.command(&command),
            })
            .map_err(|error| error.to_string());
        let text = match ran {
            Ok(text) => text,
            Err(error) if !array => return Err(error),
            Err(error) => {
                let undone = undo_to(document, depth)?;
                return Ok(refused_entry(id, i, &error, undone));
            }
        };
        let result = parse_result(&text)?;
        if mitcad_mcp::recomputed(&result) {
            times.push(query(document, "recompute_times")?);
        }
        let failed = mitcad_mcp::entry_failed(&result);
        results.push(result);
        resolved_entries.push(resolved);
        if failed && i + 1 < entries.len() {
            stopped = Some(i);
            break;
        }
    }
    // The array's steps as one, named as its last.
    let state = query(document, "document")?;
    if array && state["undo_depth"].as_u64().unwrap_or_default() > depth + 1 {
        let label = state["undo"].as_str().unwrap_or("Commands").to_owned();
        document
            .command(&json!({"cmd": "merge_undo", "depth": depth, "label": label}).to_string())
            .map_err(|e| e.to_string())?;
    }
    let after = command_snapshot(document, true, before.as_ref())?;
    let evaluated = mitcad_mcp::evaluated_features(&times);
    let mut value = Value::Object(mitcad_mcp::command_document(
        mode,
        before.as_ref(),
        &after,
        &evaluated,
    ));
    value["document"] = json!(id);
    value["applied"] = json!(true);
    value["result"] = results.last().cloned().unwrap_or(Value::Null);
    if hints {
        value["hints"] = json!([]);
        // The entries that ran as they ran (mitcad#1897), the others as
        // given.
        let commands: Vec<Value> = entries
            .iter()
            .enumerate()
            .map(|(i, entry)| {
                resolved_entries
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| (*entry).clone())
            })
            .collect();
        if let Some(request) = mitcad_mcp::command_hint_query(
            &commands,
            &results,
            before.as_ref().unwrap_or(&Value::Null),
            &after,
        ) {
            // Optional feedback must never turn an already applied edit into
            // a refusal. The query's own tests cover the shared rules.
            match document.query(&request.to_string()) {
                Ok(text) => {
                    if let Ok(review) = parse_result(&text) {
                        value["hints"] = mitcad_mcp::command_hints(&review);
                    }
                }
                Err(error) => eprintln!("MCP modeling hints unavailable: {error}"),
            }
        }
    }
    if array {
        value["ran"] = json!(results.len());
        value["results"] = Value::Array(results);
        if let Some(i) = stopped {
            value["stopped_at"] = json!(i);
        }
    }
    // An error only when a feature the (last) command added or edited
    // fails; the others are listed (mitcad#401).
    // Which edges of a failed fillet or chamfer fail alone (mitcad#1587).
    let spent_ms = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX);
    if let Ok(text) = document.mcp_diagnose_dressups(&value.to_string(), spent_ms)
        && let Ok(diagnosed) = serde_json::from_str(&text)
    {
        value = diagnosed;
    }
    let is_error = mitcad_mcp::command_outcome(&mut value);
    Ok(ToolResult { value, is_error })
}

/// The package folder a URDF export writes beside `path` (mitcad#2100), in
/// both servers (mitcad#6147): an existing one only with `overwrite`;
/// nothing to check for other formats, nor for a name that is no package's
/// (`../arm`), which the export refuses in words before it writes.
fn urdf_folder(arguments: &Value, path: &Path, overwrite: bool) -> Result<(), String> {
    if arguments.get("format").and_then(Value::as_str) != Some("urdf") {
        return Ok(());
    }
    let package = match arguments.get("package").and_then(Value::as_str) {
        Some(package) if !mitcad_model_commands::exchange::urdf::is_package_name(package) => {
            return Ok(());
        }
        Some(package) => package.to_owned(),
        None => mitcad_model_commands::exchange::urdf::package_name(
            path.file_stem().and_then(|s| s.to_str()).unwrap_or("robot"),
        ),
    };
    let folder = path.parent().map(|p| p.join(&package));
    if !overwrite && folder.as_ref().is_some_and(|f| f.exists()) {
        return Err(format!(
            "the package folder {package} exists; model_export requires overwrite: true"
        ));
    }
    Ok(())
}

/// The files of Export on Save (mitcad#7241) for a design just saved at
/// `path` by an agent that asked for them. They go into the design's own
/// folder or one inside it, and so stay in the workspace: no project and no
/// folder of this computer is given, and a folder kept in a design never
/// leads outside. Existing files only with `overwrite`, as `model_export`'s.
fn export_saved(document: &mut Document, path: &Path, overwrite: bool) -> Result<Value, String> {
    if geometry_failed(&snapshot(document)?) {
        return Err("document has failed features; inspect and fix them before export".to_owned());
    }
    let command = json!({"cmd": "write_export_on_save", "design": path_text(path)?,
                         "replace": overwrite});
    let result = document
        .command(&command.to_string())
        .map_err(|e| e.to_string())?;
    parse_result(&result)
}

/// The files a 3MF export of the design's print plates writes beside its
/// path (mitcad#1490): one per plate that prints something with `"plates":
/// "file_per_plate"`, named as the export names them, to be checked as
/// new files in the workspace before anything is written; none otherwise.
fn plate_outputs(document: &Document, command: &Value) -> Vec<PathBuf> {
    if command["cmd"] != "export" || command["plates"] != "file_per_plate" {
        return Vec::new();
    }
    let Some(path) = command["path"].as_str() else {
        return Vec::new();
    };
    document
        .0
        .plate_files(path)
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

/// Completes a `model_export`'s command for `document` and refuses what
/// MCP must not export (mitcad#689: both servers): a drawing's title block
/// names the design (`title`); a USDZ's texture paths are relative to the
/// design's folder, and only textures embedded in the design are read; a
/// document with failed features is not exported.
fn prepare_export(
    document: &Document,
    command: &mut Value,
    title: &str,
    design_folder: Option<&str>,
) -> Result<(), String> {
    if command["cmd"] == "export_drawing" && command.get("title").is_none() {
        command["title"] = json!(title);
    }
    if command["cmd"] == "export" && command["format"] == "usdz" {
        if let Some(folder) = design_folder {
            command["design_folder"] = json!(folder);
        }
        for appearance in document.0.custom_appearances() {
            if let Some(texture) = &appearance.texture
                && texture.slots().any(|(_, _, data)| data.is_none())
            {
                return Err("USDZ export through MCP requires embedded texture images; external texture files are not read".to_owned());
            }
        }
    }
    // The print appearances' height images (mitcad#6169): embedded
    // ones only.
    if command["cmd"] == "export" && command["print_textures"] == true {
        for appearance in document.0.custom_appearances() {
            if let Some(texture) = &appearance.texture
                && texture
                    .displacement
                    .as_ref()
                    .is_some_and(|map| map.data.is_none())
            {
                return Err("print_textures through MCP requires embedded height images; external image files are not read".to_owned());
            }
        }
    }
    if geometry_failed(&snapshot(document)?) {
        return Err("document has failed features; inspect and fix them before export".to_owned());
    }
    Ok(())
}

impl Document {
    /// A live `model_export` (mitcad#689): the model command that writes
    /// `arguments`' export to `path`, which the application found to be a
    /// new file in a folder for designs, with the other files it writes
    /// (`outputs`, to be checked the same way) and whether it is a drawing
    /// ([`Document::mcp_export_drawing`] writes those). `title` names the
    /// design in a drawing's title block; `design_folder` is the design's
    /// folder (empty for an unsaved design).
    pub fn mcp_export_plan(
        &self,
        arguments: &str,
        path: &str,
        title: &str,
        design_folder: &str,
    ) -> Result<String, crate::ApiError> {
        let arguments: Value = serde_json::from_str(arguments)
            .map_err(|error| crate::ApiError(format!("invalid MCP export JSON: {error}")))?;
        let plan = export_plan(&arguments, Path::new(path)).map_err(crate::ApiError)?;
        // A URDF package's folder beside the path, as headless (mitcad#6147).
        let overwrite = boolean(&arguments, "overwrite", false).map_err(crate::ApiError)?;
        urdf_folder(&arguments, Path::new(path), overwrite).map_err(crate::ApiError)?;
        let mut command = plan.command;
        let folder = (!design_folder.is_empty()).then_some(design_folder);
        prepare_export(self, &mut command, title, folder).map_err(crate::ApiError)?;
        // A file per print plate beside the path (mitcad#1490), checked as
        // the other outputs are.
        let outputs = plan
            .extra
            .iter()
            .cloned()
            .chain(plate_outputs(self, &command))
            .map(|extra| path_text(&extra).map(str::to_owned))
            .collect::<Result<Vec<_>, _>>()
            .map_err(crate::ApiError)?;
        let drawing = command["cmd"] == "export_drawing";
        Ok(json!({"command": command, "outputs": outputs, "drawing": drawing}).to_string())
    }

    /// Writes a URDF package (mitcad#6158) whose every file `workspace`
    /// takes, existing ones only with `overwrite`; nothing is written when
    /// one is refused. Under the memory guard of a command.
    fn package_export(
        &mut self,
        command: &Value,
        workspace: &Workspace,
        overwrite: bool,
    ) -> Result<Value, crate::ApiError> {
        self.guarded_model_action(|document| {
            mitcad_ffi_commands::export_urdf_checked(document, &command.to_string(), &|output| {
                workspace.check_package_file(Path::new(output), overwrite)
            })
        })
    }

    /// A live agent's URDF package (mitcad#6158): the application's export
    /// job, with its folders for designs and `overwrite` in the command.
    pub(crate) fn folder_package_export(
        &mut self,
        mut command: Value,
    ) -> Result<String, crate::ApiError> {
        let (workspace, overwrite) = take_package_folders(&mut command).map_err(crate::ApiError)?;
        self.package_export(&command, &workspace, overwrite)
            .map(|result| result.to_string())
    }

    /// Writes a live drawing export's files (mitcad#689): each, the further
    /// sheets too, must be a new file beside the first, whose folder the
    /// application checked, or with `overwrite` an existing regular file
    /// there (mitcad#1569); nothing is written before every one is.
    pub fn mcp_export_drawing(
        &self,
        command: &str,
        overwrite: bool,
    ) -> Result<String, crate::ApiError> {
        let request: Value = serde_json::from_str(command)
            .map_err(|error| crate::ApiError(format!("invalid MCP export JSON: {error}")))?;
        let first = request["path"]
            .as_str()
            .ok_or_else(|| crate::ApiError("the drawing has no path".to_owned()))?;
        let folder = Path::new(first).parent().map(Path::to_path_buf);
        let result = mitcad_ffi_commands::export_drawing_checked(&self.0, command, &|output| {
            let output = Path::new(output);
            if output.parent().map(Path::to_path_buf) != folder {
                return Err(format!("{} is not beside {first}", output.display()));
            }
            match fs::symlink_metadata(output) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(format!("cannot inspect {}: {e}", output.display())),
                // A link is never followed out of the folder.
                Ok(metadata) if !metadata.file_type().is_file() => {
                    Err(format!("{} is not a regular file", output.display()))
                }
                Ok(_) if overwrite => Ok(()),
                Ok(_) => Err(format!(
                    "{} already exists: pass overwrite: true to replace it",
                    output.display()
                )),
            }
        })
        .map_err(|e| crate::ApiError(e.to_string()))?;
        Ok(result.to_string())
    }

    /// The live server's `model_render` (mitcad#1487): the headless
    /// server's picture of the design at the marker, whatever the window
    /// shows. `document` is the window's handle; `path` (empty for none) a
    /// new `.png` file (`.svg` for line art, mitcad#1736) the application
    /// checked. The result as the tool gives it; a refusal has `error`
    /// (and `error_code`).
    pub fn mcp_render(
        &self,
        arguments: &str,
        document: &str,
        path: &str,
    ) -> Result<String, crate::ApiError> {
        let arguments: Value = serde_json::from_str(arguments)
            .map_err(|error| crate::ApiError(format!("invalid MCP render JSON: {error}")))?;
        if arguments.get("quality").and_then(Value::as_str) == Some("raytrace") {
            return Err(crate::ApiError(
                "the live server draws quality fast only; ray-traced pictures are the headless server's (mitcad-cli mcp)".to_owned(),
            ));
        }
        let path = (!path.is_empty()).then(|| Path::new(path));
        if let Some(path) = path {
            require_extension(path, render::extension(&arguments)).map_err(crate::ApiError)?;
        }
        let result =
            render::answer(&self.0, document, &arguments, path).map_err(crate::ApiError)?;
        Ok(result.value.to_string())
    }
}

/// The queries of a live `model_command`'s snapshot before the command or
/// `after` it, by the key each answer goes under (mitcad#689,
/// `mitcad_mcp::snapshot_queries`); `before` is the snapshot before it, or
/// empty.
pub fn mcp_snapshot_queries(after: bool, before: &str) -> String {
    let before: Option<Value> = serde_json::from_str(before).ok();
    let mut queries = Map::new();
    for (key, request) in mitcad_mcp::snapshot_queries(after, before.as_ref()) {
        let request: Value = serde_json::from_str(&request).expect("a query of our own");
        queries.insert(key.to_owned(), request);
    }
    Value::Object(queries).to_string()
}

/// The document's part of a live `model_command`'s result (mitcad#689):
/// `mode` (`changed`, `full`, `none`), the snapshots `before` (empty when
/// the mode needs none) and `after`, and `times`, the `recompute_times`
/// answers of the commands that recomputed (a JSON array).
pub fn mcp_command_document(
    mode: &str,
    before: &str,
    after: &str,
    times: &str,
) -> Result<String, crate::ApiError> {
    let read = |text: &str| -> Result<Value, crate::ApiError> {
        serde_json::from_str(text)
            .map_err(|error| crate::ApiError(format!("invalid MCP snapshot JSON: {error}")))
    };
    let mode = TimelineMode::parse(mode).map_err(crate::ApiError)?;
    let before = if before.is_empty() {
        None
    } else {
        Some(read(before)?)
    };
    let after = read(after)?;
    let times = read(times)?;
    let evaluated = mitcad_mcp::evaluated_features(times.as_array().into_iter().flatten());
    Ok(Value::Object(mitcad_mcp::command_document(
        mode,
        before.as_ref(),
        &after,
        &evaluated,
    ))
    .to_string())
}

/// The scoped review request for a live model_command's direct edits, or
/// empty when no feature was added or edited. Snapshots are as above.
pub fn mcp_command_hint_query(
    commands: &str,
    results: &str,
    before: &str,
    after: &str,
) -> Result<String, crate::ApiError> {
    let read = |text: &str| -> Result<Value, crate::ApiError> {
        serde_json::from_str(text)
            .map_err(|error| crate::ApiError(format!("invalid MCP hint JSON: {error}")))
    };
    let commands = read(commands)?;
    let results = read(results)?;
    let before = read(before)?;
    let after = read(after)?;
    let array = |value: Value| -> Result<Vec<Value>, crate::ApiError> {
        value
            .as_array()
            .cloned()
            .ok_or_else(|| crate::ApiError("MCP hint entries must be arrays".to_owned()))
    };
    Ok(
        mitcad_mcp::command_hint_query(&array(commands)?, &array(results)?, &before, &after)
            .map_or_else(String::new, |query| query.to_string()),
    )
}

/// The bounded hints of the shared design_review result.
pub fn mcp_command_hints(review: &str) -> Result<String, crate::ApiError> {
    let review: Value = serde_json::from_str(review)
        .map_err(|error| crate::ApiError(format!("invalid MCP review JSON: {error}")))?;
    Ok(mitcad_mcp::command_hints(&review).to_string())
}

/// Whether a live command array stops after an entry whose model result
/// is `result` (mitcad#689): a feature it added or edited failed.
pub fn mcp_entry_failed(result: &str) -> bool {
    serde_json::from_str::<Value>(result).is_ok_and(|result| mitcad_mcp::entry_failed(&result))
}

/// Whether a model result says the command recomputed, so that the
/// `recompute_times` query tells what (mitcad#689).
pub fn mcp_recomputed(result: &str) -> bool {
    serde_json::from_str::<Value>(result).is_ok_and(|result| mitcad_mcp::recomputed(&result))
}

/// The live command array's entries from `from` on that only set
/// parameters (mitcad#7909): `{"count", "command"}`, the command that sets
/// them with one rebuild, or `{}`.
pub fn mcp_parameter_run(entries: &str, from: usize) -> Result<String, crate::ApiError> {
    let entries: Vec<Value> = serde_json::from_str(entries)
        .map_err(|error| crate::ApiError(format!("invalid MCP command array JSON: {error}")))?;
    let entries: Vec<&Value> = entries.iter().collect();
    Ok(match mitcad_mcp::parameter_run(&entries, from) {
        Some((count, command)) => json!({"count": count, "command": command}),
        None => json!({}),
    }
    .to_string())
}

/// Those entries' own results from the model's `answer` to that command, a
/// JSON array; empty where they have to run one by one.
pub fn mcp_parameter_run_results(answer: &str) -> Result<String, crate::ApiError> {
    let answer: Value = serde_json::from_str(answer)
        .map_err(|error| crate::ApiError(format!("invalid MCP result JSON: {error}")))?;
    let results = mitcad_mcp::parameter_run_results(&answer).unwrap_or_default();
    Ok(Value::Array(results).to_string())
}

/// Live MCP's references between array entries (mitcad#1897): why the
/// names and references of the commands `entries` (a JSON array) refuse
/// them before any runs, as `{"entry", "error"}`, or `{}`.
pub fn mcp_check_refs(entries: &str) -> Result<String, crate::ApiError> {
    let entries: Vec<Value> = serde_json::from_str(entries)
        .map_err(|error| crate::ApiError(format!("invalid MCP command array JSON: {error}")))?;
    let entries: Vec<&Value> = entries.iter().collect();
    Ok(match mitcad_mcp::check_refs(&entries) {
        Ok(()) => "{}".to_owned(),
        Err((entry, error)) => json!({"entry": entry, "error": error}).to_string(),
    })
}

/// Live MCP's references between array entries (mitcad#1897): entry
/// `index` of `entries` (a JSON array) without its `as` and with its
/// references replaced by what they name in `results` (the results of the
/// entries before it). The application checks an entry that had any again
/// as the command it makes (`validate_mcp_document_command`), as the
/// headless server does.
pub fn mcp_resolve_entry(
    entries: &str,
    index: usize,
    results: &str,
) -> Result<String, crate::ApiError> {
    let entries: Vec<Value> = serde_json::from_str(entries)
        .map_err(|error| crate::ApiError(format!("invalid MCP command array JSON: {error}")))?;
    let results: Vec<Value> = serde_json::from_str(results)
        .map_err(|error| crate::ApiError(format!("invalid MCP results JSON: {error}")))?;
    let list: Vec<&Value> = entries.iter().collect();
    let resolved = mitcad_mcp::resolve_entry(&list, index, &results).map_err(crate::ApiError)?;
    Ok(resolved.to_string())
}

fn success(value: Value) -> Result<ToolResult, String> {
    Ok(ToolResult {
        value,
        is_error: false,
    })
}

fn string<'a>(value: &'a Value, field: &str) -> Result<&'a str, String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("{field} must be a nonempty string"))
}

fn object<'a>(value: &'a Value, field: &str) -> Result<&'a Value, String> {
    value
        .get(field)
        .filter(|v| v.is_object())
        .ok_or_else(|| format!("{field} must be an object"))
}

fn boolean(value: &Value, field: &str, default: bool) -> Result<bool, String> {
    match value.get(field) {
        None => Ok(default),
        Some(value) => value
            .as_bool()
            .ok_or_else(|| format!("{field} must be a boolean")),
    }
}

fn parse_result(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|e| format!("model returned invalid JSON: {e}"))
}

fn query(document: &Document, kind: &str) -> Result<Value, String> {
    parse_result(
        &document
            .query(&json!({"query": kind}).to_string())
            .map_err(|e| e.to_string())?,
    )
}

fn snapshot(document: &Document) -> Result<Value, String> {
    Ok(json!({"state": query(document, "document")?,
        "timeline": query(document, "timeline")?, "bodies": query(document, "bodies")?}))
}

fn geometry_failed(value: &Value) -> bool {
    value["timeline"]["features"]
        .as_array()
        .is_some_and(|features| {
            features
                .iter()
                .any(|feature| feature["status"].as_str() == Some("error"))
        })
}

/// A project's B-rep store as a design opened from the workspace reads it:
/// read-only, each file through the workspace's rules
/// (`mitcad_mcp::workspace`, mitcad#4488).
struct ConfinedStore<'a> {
    workspace: &'a Workspace,
    project: PathBuf,
}

impl BlobStore for ConfinedStore<'_> {
    fn get(&self, hash: &Sha256) -> io::Result<Option<Vec<u8>>> {
        let candidate = self.project.join(mitcad_model::file::brep_path(hash));
        match fs::symlink_metadata(&candidate) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
            Ok(_) => {
                let path = self
                    .workspace
                    .read_path(path_text(&candidate).map_err(io::Error::other)?)
                    .map_err(io::Error::other)?;
                read_bounded(&path, MAX_BLOB_BYTES).map(Some)
            }
        }
    }

    fn contains(&self, hash: &Sha256) -> io::Result<bool> {
        self.get(hash).map(|value| value.is_some())
    }

    fn put(&self, _hash: &Sha256, _content: &[u8]) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the MCP project store is read-only",
        ))
    }
}

fn save_single(path: &Path, text: &str) -> io::Result<()> {
    save_bytes(path, text.as_bytes())
}

/// Writes `bytes` to `path` through a new temporary file beside it
/// (`save_single`, and `model_render`'s PNG).
fn save_bytes(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Unlike the shared model save helper, exclusive creation cannot
    // follow a pre-existing symlink at the temporary file's name.
    static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);
    let parent = path
        .parent()
        .ok_or_else(|| io::Error::other("missing output parent"))?;
    let mut opened = None;
    for _ in 0..32 {
        let temporary = parent.join(format!(
            ".mitcad-mcp.{}.{}.tmp",
            std::process::id(),
            NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => {
                opened = Some((temporary, file));
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    let (temporary, mut file) =
        opened.ok_or_else(|| io::Error::other("cannot create a unique save file"))?;
    let written = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        mitcad_model::file::rename_retrying(&temporary, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(temporary);
    }
    written
}

fn require_extension(path: &Path, expected: &str) -> Result<(), String> {
    if path
        .extension()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(expected))
    {
        Ok(())
    } else {
        Err(format!("output/input must have the .{expected} extension"))
    }
}
