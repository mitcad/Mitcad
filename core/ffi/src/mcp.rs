// SPDX-License-Identifier: MIT
//! Headless CAD tools and live GUI protocol state for local MCP transports.
//! Document IO stays in the chosen headless workspace; live tools have no IO.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use mitcad_mcp::{Backend, LiveSession, TimelineMode, ToolResult, Vocabulary};
use mitcad_model::{BlobStore, Sha256};
use mitcad_model_api::DrawingApi;
use mitcad_model_api::classes::{self, ApiClass};
use serde_json::{Map, Value, json};

use crate::Document;
use crate::kernel::OcctKernel;

// model_render's ray-traced picture (mitcad#1489).
mod raytrace;
// model_render's fast picture, headless and live (mitcad#1486, mitcad#1487).
mod render;
// Workspace-only, design-only print profile sources.
mod print_import;

const MAX_DOCUMENTS: usize = 64;
const MAX_DOCUMENT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_BLOB_BYTES: u64 = 256 * 1024 * 1024;
/// The most edges or faces of a failed fillet or chamfer that MCP tries
/// one at a time to say which fail (mitcad#1587).
const MAX_ALONE: usize = 100;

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
    names.commands.sort();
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
fn vocabulary() -> &'static Vocabulary {
    static NAMES: OnceLock<Vocabulary> = OnceLock::new();
    NAMES.get_or_init(|| {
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
    // The live documents read library parts with the process's resolver.
    library_installed(&request, mitcad_model::library::link_resolver().as_deref())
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
        // A design file, not an installed library's component (mitcad#2691).
        Some(ApiClass::FileIo) if kind == "insert_component" => {
            return Err("command insert_component is not available through MCP with path, base, copy_into_project or parts: it would read a design file; insert a component of a library installed in MitCad with library ({\"id\", \"rev\", \"component\"}) instead".to_owned());
        }
        Some(class) => {
            return Err(format!(
                "command {} is not available through MCP: it is a {} command; use document_save or model_export for output",
                mitcad_mcp::echoed(kind),
                class.name()
            ));
        }
        // With the commands MCP permits (mitcad#714).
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
    /// unchanged. A result without such a feature comes back as it was.
    pub fn mcp_diagnose_dressups(&mut self, result: &str) -> Result<String, crate::ApiError> {
        let mut value: Value = serde_json::from_str(result)
            .map_err(|error| crate::ApiError(format!("invalid MCP result JSON: {error}")))?;
        let failed: Vec<String> = value
            .pointer("/result/failed_features")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|f| f["edited"] == true)
            .filter_map(|f| f["uid"].as_str().map(str::to_owned))
            .collect();
        let mut found = Vec::new();
        for uid in failed {
            if let Some(alone) = self.dressup_alone(&uid)? {
                found.push((uid, alone));
            }
        }
        if found.is_empty() {
            return Ok(result.to_owned());
        }
        self.clear_preview();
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
    /// one with fewer than two or more than [`MAX_ALONE`] of them.
    fn dressup_alone(&mut self, uid: &str) -> Result<Option<Value>, crate::ApiError> {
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
        if items.len() < 2 || items.len() > MAX_ALONE {
            return Ok(None);
        }
        let mut fail = Vec::new();
        let mut succeed = 0u64;
        for (set, key, name) in &items {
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
            let preview =
                self.preview(&json!({"cmd": "edit_feature", "uid": uid, "def": alone}).to_string());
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
    pub fn validate_mcp_document_command(
        &self,
        request: &str,
        print_libraries: bool,
        project: &str,
    ) -> Result<String, crate::ApiError> {
        let request: Value = serde_json::from_str(request)
            .map_err(|error| crate::ApiError(format!("invalid MCP command JSON: {error}")))?;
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

fn opened_document_validation(
    document: &mitcad_model::Document<OcctKernel>,
    request: &Value,
) -> Result<(), crate::ApiError> {
    if classes::command_class_in(document, request) != Some(ApiClass::Model) {
        return Err(crate::ApiError("command is not available through MCP: it would read a stored font file; use an installed font or stored outlines".to_owned()));
    }
    // A library part is read only from the libraries on this computer
    // (mitcad#2691): MCP cannot fetch one.
    library_installed(request, document.link_resolver().as_deref()).map_err(crate::ApiError)
}

/// MCP's refusal of a library part that is not on this computer
/// (mitcad#2691), the library as the client named it.
fn not_installed(library: &str) -> String {
    format!(
        "the library {} is not installed: install it in MitCad first",
        mitcad_mcp::echoed(library)
    )
}

/// A library part a call reads is installed in `resolver`'s libraries
/// (mitcad#2691); a call that reads none passes.
fn library_installed(
    request: &Value,
    resolver: Option<&dyn mitcad_model::LinkResolver>,
) -> Result<(), String> {
    match classes::uninstalled_library(resolver, request) {
        Some(library) => Err(not_installed(&library)),
        None => Ok(()),
    }
}

fn validate_query(request: &Value) -> Result<(), String> {
    if !request.is_object() {
        return Err("MCP queries must be single JSON objects".to_owned());
    }
    let kind = string(request, "query").map_err(|_| mitcad_mcp::missing_name(request, "query"))?;
    // A name the API lacks, with the queries MCP permits (mitcad#714).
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
        let mut document = crate::new_document();
        document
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
        // The model's ordinary load_design also reads per-user display
        // state and finds projects above the workspace. Use only this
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
                mitcad_model::Document::from_json_in(&text, &store, OcctKernel)
            }
            None => mitcad_model::Document::from_json(&text, OcctKernel),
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
        let mut document = Box::new(Document(model));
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

impl Backend for CadBackend {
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
                let request = object(arguments, "query")?;
                validate_query(request)?;
                let opened = self.document(id)?;
                library_installed(request, opened.document.0.link_resolver().as_deref())?;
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
                let mut prepare = |document: &mut mitcad_model::Document<OcctKernel>| {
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
                save_single(&path, &opened.document.to_json()).map_err(|e| e.to_string())?;
                opened
                    .document
                    .command(r#"{"cmd":"mark_saved"}"#)
                    .map_err(|e| e.to_string())?;
                opened.path = Some(path.clone());
                success(json!({"document": id, "path": path,
                    "state": query(&opened.document, "document")?}))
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
                    let result = opened
                        .document
                        .0
                        .export_drawing_checked(&command.to_string(), |output| {
                            self.export_path(output, overwrite).map(|_| ())
                        })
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
                    "model_folders": [path_text(&self.workspace.root)?],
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

/// Undoes the steps after `depth` (a refused array entry, mitcad#689);
/// how many.
fn undo_to(document: &mut Document, depth: u64) -> Result<usize, String> {
    let mut undone = 0;
    loop {
        let now = undo_depth(document)?;
        if now <= depth {
            return Ok(undone);
        }
        document
            .command(r#"{"cmd":"undo"}"#)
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
/// become one undo step. The result holds the document by `mode`.
fn run_commands(
    id: &str,
    document: &mut Document,
    entries: &[&Value],
    prepared: &[Option<print_import::PreparedPrintImport>],
    array: bool,
    mode: TimelineMode,
    hints: bool,
) -> Result<ToolResult, String> {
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
    for (i, entry) in entries.iter().enumerate() {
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
                Some(reader) => {
                    use mitcad_model_api::PrintImportApi;
                    document.guarded_model_action(|doc| {
                        if let Some(reason) =
                            doc.monitor().and_then(|monitor| monitor.cancel_reason())
                        {
                            return Err(crate::ApiError(reason));
                        }
                        doc.command_with_print_reader(&command, reader)
                    })
                }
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
    if let Ok(text) = document.mcp_diagnose_dressups(&value.to_string())
        && let Ok(diagnosed) = serde_json::from_str(&text)
    {
        value = diagnosed;
    }
    let is_error = mitcad_mcp::command_outcome(&mut value);
    Ok(ToolResult { value, is_error })
}

/// A `model_export` call's model command writing to `path`, and the other
/// files it writes (an OBJ's .mtl beside it); the same in the headless and
/// the live server (mitcad#689). A drawing's further sheets are checked as
/// the drawing names them.
struct ExportPlan {
    command: Value,
    extra: Vec<PathBuf>,
}

fn export_plan(arguments: &Value, path: &Path) -> Result<ExportPlan, String> {
    let format = string(arguments, "format")?;
    if !matches!(
        format,
        "step" | "iges" | "brep" | "stl" | "obj" | "3mf" | "usdz" | "urdf" | "dxf" | "pdf" | "svg"
    ) {
        return Err(format!("unknown export format “{format}”"));
    }
    // A cut sheet kept in the design (mitcad#853): DXF or SVG of its parts'
    // outlines, their names on the layer LABEL with labels.
    if arguments.get("cut_sheet").is_some() {
        if !matches!(format, "dxf" | "svg") {
            return Err("a cut sheet is written as DXF or SVG".to_owned());
        }
        if let Some(key) = [
            "drawing",
            "sketch",
            "flat_pattern",
            "bodies",
            "construction",
            "points",
        ]
        .into_iter()
        .chain(THREE_MF_FIELDS)
        .chain(BED_FIELDS)
        .chain(["occurrence", "refinement", "animation", "print_colors"])
        .chain(URDF_FIELDS)
        .find(|k| arguments.get(*k).is_some())
        {
            return Err(format!("cut_sheet does not take {key}"));
        }
        let cut_sheet = string(arguments, "cut_sheet")?;
        let labels = match arguments.get("labels") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(labels)) => *labels,
            Some(_) => return Err("labels must be true or false".to_owned()),
        };
        require_extension(path, format)?;
        let text = path_text(path)?;
        return Ok(ExportPlan {
            command: json!({"cmd": "export_cut_sheet", "path": text, "drawing": cut_sheet,
                            "labels": labels}),
            extra: Vec::new(),
        });
    }
    if arguments.get("labels").is_some() {
        return Err("labels is only accepted with cut_sheet".to_owned());
    }
    // Drawings (mitcad#471): PDF and SVG, and DXF with drawing.
    let drawing = match arguments.get("drawing") {
        Some(options) => Some(
            options
                .as_object()
                .ok_or_else(|| "drawing must be an object".to_owned())?
                .clone(),
        ),
        None if matches!(format, "pdf" | "svg") => Some(Map::new()),
        None => None,
    };
    if let Some(options) = &drawing {
        if !matches!(format, "pdf" | "svg" | "dxf") {
            return Err("drawing is only accepted for PDF, SVG or DXF export".to_owned());
        }
        if arguments.get("sketch").is_some() || arguments.get("flat_pattern").is_some() {
            return Err("a drawing uses bodies, not sketch or flat_pattern".to_owned());
        }
        if let Some(key) = ["cmd", "path", "bodies", "format"]
            .into_iter()
            .find(|k| options.contains_key(*k))
        {
            return Err(format!("drawing must not hold {key}"));
        }
    }
    // DXF: a sketch, or a sheet body's Flat Pattern (mitcad#210).
    let (sketch, flat) = if format == "dxf" && drawing.is_none() {
        if arguments.get("bodies").is_some() {
            return Err("DXF export uses sketch or flat_pattern, not bodies".to_owned());
        }
        match (arguments.get("sketch"), arguments.get("flat_pattern")) {
            (Some(_), None) => (Some(string(arguments, "sketch")?), None),
            (None, Some(_)) => (None, Some(string(arguments, "flat_pattern")?)),
            _ => {
                return Err("DXF export needs either sketch or flat_pattern".to_owned());
            }
        }
    } else if format == "iges" && arguments.get("sketch").is_some() {
        // IGES: a sketch's curves as wire geometry (mitcad#3540).
        if arguments.get("bodies").is_some() {
            return Err("an IGES export of a sketch does not take bodies".to_owned());
        }
        if arguments.get("flat_pattern").is_some() {
            return Err("flat_pattern is only accepted for DXF export".to_owned());
        }
        (Some(string(arguments, "sketch")?), None)
    } else {
        if arguments.get("sketch").is_some() || arguments.get("flat_pattern").is_some() {
            return Err(
                "sketch is only accepted for DXF and IGES export, flat_pattern for DXF".to_owned(),
            );
        }
        (None, None)
    };
    // A sketch's construction geometry only when asked for (mitcad#1445).
    let construction = match arguments.get("construction") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(construction)) => *construction,
        Some(_) => return Err("construction must be true or false".to_owned()),
    };
    if construction && sketch.is_none() {
        return Err("construction is only accepted with sketch".to_owned());
    }
    // A sketch's free-standing points unless left out (mitcad#1963).
    let points = match arguments.get("points") {
        None | Some(Value::Null) => true,
        Some(Value::Bool(points)) => *points,
        Some(_) => return Err("points must be true or false".to_owned()),
    };
    if arguments.get("points").is_some_and(|p| !p.is_null()) && sketch.is_none() {
        return Err("points is only accepted with sketch".to_owned());
    }
    // A 3MF's print plates, slicer and placements, and the print bed of a
    // 3MF, STL or OBJ (mitcad#1490): passed on to `export` as given, which
    // checks them and refuses what it does not take together (bodies with
    // plates).
    // A mesh's tolerances (mitcad#1569), checked by `export` as the CLI's
    // and the application's are.
    // A USDZ's animation (mitcad#1597), checked by `export`.
    let given: Vec<&str> = THREE_MF_FIELDS
        .into_iter()
        .chain(BED_FIELDS)
        .chain(["occurrence", "refinement", "animation", "print_colors"])
        .chain(URDF_FIELDS)
        .filter(|k| arguments.get(*k).is_some())
        .collect();
    if given.contains(&"refinement") && !matches!(format, "stl" | "obj" | "3mf" | "usdz" | "urdf") {
        return Err(format!(
            "refinement is for the mesh of an STL, OBJ, 3MF, USDZ or URDF export, not {format}"
        ));
    }
    // A URDF package's name and its joints' effort and velocity
    // (mitcad#2100).
    if let Some(key) = given.iter().copied().find(|k| URDF_FIELDS.contains(k))
        && format != "urdf"
    {
        return Err(format!("{key} is for URDF export (format urdf)"));
    }
    if given.contains(&"animation") && format != "usdz" {
        return Err(format!(
            "animation is for USDZ export (format usdz), not {format}: time-sampled placements \
             of the occurrences and bodies"
        ));
    }
    // Print colours by height (mitcad#1596): a USDZ's.
    if given.contains(&"print_colors") && format != "usdz" {
        return Err(format!(
            "print_colors is for a USDZ export, not {format}: a 3MF for a slicer gets the \
             filament changes themselves with dialect"
        ));
    }
    let body_export = drawing.is_none() && sketch.is_none() && flat.is_none();
    if let Some(key) = given.iter().copied().find(|k| THREE_MF_FIELDS.contains(k))
        && format != "3mf"
    {
        return Err(format!(
            "{key} is for 3MF export (format 3mf): the print plates, a slicer's settings and the \
             placements picked go into 3MF files"
        ));
    }
    if let Some(key) = given.iter().copied().find(|k| BED_FIELDS.contains(k))
        && !matches!(format, "3mf" | "stl" | "obj")
    {
        return Err(format!(
            "{key} is for the print bed of a 3MF, STL or OBJ export"
        ));
    }
    if let Some(key) = given.first()
        && !body_export
    {
        return Err(format!(
            "{key} is for an export of the bodies, not of a drawing, sketch or Flat Pattern"
        ));
    }
    let bodies = arguments.get("bodies");
    if let Some(bodies) = bodies
        && !bodies
            .as_array()
            .is_some_and(|items| items.iter().all(Value::is_string))
    {
        return Err("bodies must be an array of strings".to_owned());
    }
    let text = path_text(path)?;
    let mut extra = Vec::new();
    let mut command = if let Some(options) = drawing {
        require_extension(path, format)?;
        let mut command = Value::Object(options);
        command["cmd"] = json!("export_drawing");
        command["path"] = json!(text);
        command
    } else if let Some(sketch) = sketch {
        // A sketch to IGES (mitcad#3540): .igs or .iges.
        if format == "dxf" || require_extension(path, "igs").is_err() {
            require_extension(path, format)?;
        }
        json!({"cmd": "export_sketch", "path": text, "sketch": sketch,
               "construction": construction, "points": points})
    } else if let Some(body) = flat {
        require_extension(path, "dxf")?;
        json!({"cmd": "export_flat_pattern_dxf", "path": text, "body": body})
    } else {
        if format == "obj" {
            // OCCT also writes <name>.mtl beside an OBJ.
            require_extension(path, "obj")?;
            extra.push(path.with_extension("mtl"));
        }
        json!({"cmd": "export", "path": text, "format": format})
    };
    if let Some(bodies) = bodies {
        command["bodies"] = bodies.clone();
    }
    for key in given {
        command[key] = arguments[key].clone();
    }
    Ok(ExportPlan { command, extra })
}

/// The `export` fields of a 3MF that `model_export` passes on
/// (mitcad#1490): the design's print plates, the slicer whose settings go
/// with the bodies and the placements picked.
const THREE_MF_FIELDS: [&str; 5] = ["plates", "plate", "dialect", "occurrences", "whole"];

/// The `export` fields of a URDF package that `model_export` passes on
/// (mitcad#2100).
const URDF_FIELDS: [&str; 3] = ["package", "effort", "velocity"];

/// The package folder a URDF export writes beside `path` (mitcad#2100):
/// an existing one only with `overwrite`; nothing to check for other
/// formats.
fn urdf_folder(arguments: &Value, path: &Path, overwrite: bool) -> Result<(), String> {
    if arguments.get("format").and_then(Value::as_str) != Some("urdf") {
        return Ok(());
    }
    let package = match arguments.get("package").and_then(Value::as_str) {
        Some(package) => package.to_owned(),
        None => mitcad_model::exchange::urdf::package_name(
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

/// The `export` fields of the print bed (3MF, STL and OBJ) that
/// `model_export` passes on (mitcad#1490, mitcad#1491).
const BED_FIELDS: [&str; 6] = [
    "on_bed",
    "center",
    "drop",
    "auto_orient",
    "bed_face",
    "spacing",
];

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
        let result = self
            .0
            .export_drawing_checked(command, |output| {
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

struct Workspace {
    root: PathBuf,
}

impl Workspace {
    fn new(path: &str) -> Result<Self, String> {
        let root = fs::canonicalize(path).map_err(|e| format!("cannot open workspace: {e}"))?;
        path_text(&root)?;
        if !root.is_dir() {
            return Err("workspace must be an existing directory".to_owned());
        }
        Ok(Self { root })
    }

    fn candidate(&self, path: &str) -> Result<PathBuf, String> {
        let path = Path::new(path);
        if path.as_os_str().is_empty()
            || path.components().any(|c| matches!(c, Component::ParentDir))
        {
            return Err("paths must be nonempty and cannot contain '..'".to_owned());
        }
        Ok(if path.is_absolute() {
            path.to_owned()
        } else {
            self.root.join(path)
        })
    }

    fn confined(&self, path: PathBuf) -> Result<PathBuf, String> {
        path_text(&path)?;
        if path.starts_with(&self.root) {
            Ok(path)
        } else {
            Err("path leaves the MCP workspace".to_owned())
        }
    }

    fn read_path(&self, path: &str) -> Result<PathBuf, String> {
        let path = self.candidate(path)?;
        let path = self.confined(
            fs::canonicalize(&path).map_err(|e| format!("cannot open {}: {e}", path.display()))?,
        )?;
        if !path.is_file() {
            return Err("input must be a regular file".to_owned());
        }
        Ok(path)
    }

    fn write_path(&self, path: &str, overwrite: bool) -> Result<PathBuf, String> {
        let candidate = self.candidate(path)?;
        let name = candidate
            .file_name()
            .ok_or_else(|| "output must have a file name".to_owned())?;
        let parent = candidate
            .parent()
            .ok_or_else(|| "output must have a parent directory".to_owned())?;
        let parent = self.confined(
            fs::canonicalize(parent).map_err(|e| format!("output directory must exist: {e}"))?,
        )?;
        if !parent.is_dir() {
            return Err("output parent must be a directory".to_owned());
        }
        let path = parent.join(name);
        match fs::symlink_metadata(&path) {
            Ok(_) => {
                // Canonicalize even if overwrite is refused, so dangling
                // symlinks cannot be mistaken for absent output files.
                let resolved = self.confined(
                    fs::canonicalize(&path).map_err(|e| format!("cannot resolve output: {e}"))?,
                )?;
                if !resolved.is_file() {
                    return Err("output must be a regular file".to_owned());
                }
                if !overwrite {
                    return Err(
                        "output already exists; document_save requires overwrite: true".to_owned(),
                    );
                }
                Ok(resolved)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(path),
            Err(e) => Err(format!("cannot inspect output: {e}")),
        }
    }

    fn project_for(&self, file: &Path) -> Result<Option<PathBuf>, String> {
        let mut parent = file.parent();
        while let Some(directory) = parent {
            if !directory.starts_with(&self.root) {
                break;
            }
            let marker = directory.join(mitcad_model::file::PROJECT_MARKER);
            match fs::symlink_metadata(&marker) {
                Ok(_) => {
                    self.read_path(path_text(&marker)?)?;
                    return Ok(Some(directory.to_owned()));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(format!("cannot inspect project marker: {e}")),
            }
            if directory == self.root {
                break;
            }
            parent = directory.parent();
        }
        Ok(None)
    }
}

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

fn read_bounded(path: &Path, maximum: u64) -> io::Result<Vec<u8>> {
    let file = fs::File::open(path)?;
    if file.metadata()?.len() > maximum {
        return Err(io::Error::other(format!(
            "{} exceeds the MCP file size limit",
            path.display()
        )));
    }
    let mut bytes = Vec::new();
    file.take(maximum + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > maximum {
        return Err(io::Error::other("file exceeds the MCP file size limit"));
    }
    Ok(bytes)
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

fn path_text(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| "MCP paths must be valid UTF-8".to_owned())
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
