// SPDX-License-Identifier: MIT
//! The JSON commands of MitCad Cloud for the application and mitcad-cli
//! (`core/model-api/src/reference/documents.md`, "MitCad Cloud"). Every answer has
//! `error` (null, or `class`, `message` and `detail`) and `session` (null,
//! or the rotated refresh token the application stores, with its
//! `generation`); its other fields are the command's.
//!
//! A command names its service (`service`, the address) or a working copy
//! (`root`, a folder inside one), whose state names the service.

use std::path::{Path, PathBuf};

use mitcad_vcs::remote::Control;
use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::events;
use crate::http::Service;
use crate::session;
use crate::types::{ResourceKind, Role};
use crate::workcopy::{self, Choice, Origin, Uploaded, WorkingCopy};
use crate::{auth, rights};

pub(crate) fn text<'a>(command: &'a Value, name: &str) -> Result<&'a str> {
    command
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| CloudError::invalid(format!("the command needs \"{name}\"")))
}

pub(crate) fn optional<'a>(command: &'a Value, name: &str) -> Option<&'a str> {
    command
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
}

pub(crate) fn flag(command: &Value, name: &str) -> bool {
    command.get(name).and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn strings(command: &Value, name: &str) -> Vec<String> {
    command
        .get(name)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The client's name the service shows with a lock ("MitCad 0.70").
fn client_name(command: &Value) -> String {
    optional(command, "client")
        .map(|name| name.chars().take(200).collect())
        .unwrap_or_else(mitcad_appinfo::program)
}

/// Runs a command; the answer in JSON (also for failures).
pub fn run(json: &str, control: Option<&Control>) -> String {
    let command: Value = match serde_json::from_str(json) {
        Ok(command) => command,
        Err(e) => {
            return failed(
                &CloudError::invalid(format!("not a JSON command: {e}")),
                None,
            );
        }
    };
    let service = service_of(&command).ok();
    let answer = dispatch(&command, control);
    // A public feedback limit read has no session. Leave any rotated
    // credentials for authenticated commands to return.
    let session = if optional(&command, "cmd") == Some("feedback_policy")
        && flag(&command, "without_account")
        || optional(&command, "cmd").is_some_and(leaves_rotated)
        || flag(&command, "leave_session")
    {
        Value::Null
    } else {
        service.as_ref().map_or(Value::Null, session::take_rotated)
    };
    match answer {
        Ok(mut value) => {
            if !value.is_object() {
                value = json!({"value": value});
            }
            value["error"] = Value::Null;
            value["session"] = session;
            value.to_string()
        }
        Err(error) => {
            let mut value: Value =
                serde_json::from_str(&failed(&error, None)).unwrap_or(Value::Null);
            value["session"] = session;
            // A working copy's state goes with a failed transfer, so the
            // status bar shows what waits.
            if let Some(root) = optional(&command, "root")
                && let Ok(copy) = WorkingCopy::find(Path::new(root))
            {
                value["status"] = workcopy::status_json(&copy);
            }
            // A report that could not be sent now waits in the outbox.
            if let Some(outbox) = optional(&command, "outbox") {
                value["waiting"] = json!(crate::feedback::waiting(Path::new(outbox)).len());
            }
            value.to_string()
        }
    }
}

/// The commands without the network that the application runs in between
/// and whose answer's `session` it does not read (mitcad#1959): a refresh
/// token rotated meanwhile (a live events' thread reconnecting) waits for
/// the next command that hands it over. Any other command does the same
/// with `leave_session` (a closed window's `lock_release`, whose answer
/// nobody keeps, mitcad#6469).
fn leaves_rotated(command: &str) -> bool {
    matches!(
        command,
        "session"
            | "watch"
            | "unwatch"
            | "events"
            | "status"
            | "file"
            | "project_tree"
            | "save"
            | "settings_keys"
            | "settings_at_default"
            | "settings_sync_state"
            | "settings_sync_changed"
            | "settings_sync_take"
            | "settings_sync_stop"
            | "settings_sync_options"
            | "settings_sync_watch"
            | "settings_sync_unwatch"
            | "settings_sync_events"
    )
}

fn failed(error: &CloudError, session: Option<Value>) -> String {
    json!({"error": error, "session": session}).to_string()
}

/// The service a command names, directly or by its working copy.
fn service_of(command: &Value) -> Result<Service> {
    if let Some(address) = optional(command, "service") {
        return Service::parse(address);
    }
    let root = text(command, "root")?;
    WorkingCopy::find(Path::new(root))?.service()
}

fn copy_of(command: &Value) -> Result<WorkingCopy> {
    WorkingCopy::find(Path::new(text(command, "root")?))
}

fn dispatch(command: &Value, control: Option<&Control>) -> Result<Value> {
    let name = text(command, "cmd")?;
    match name {
        // Sign-in (no working copy).
        "session" => Ok(json!(session::info(&service_of(command)?))),
        "sign_in_start" => Ok(json!(auth::start(&service_of(command)?)?)),
        "sign_in_wait" => Ok(json!(auth::wait(text(command, "pending")?, control)?)),
        "sign_in_cancel" => Ok(json!({"cancelled": auth::cancel(text(command, "pending")?)})),
        "resume" => {
            let service = service_of(command)?;
            let account = session::resume(&service, text(command, "refresh_token")?)?;
            Ok(json!({"account": account}))
        }
        "sign_out" => {
            let service = service_of(command)?;
            events::stop_all(&service);
            Ok(json!({"signed_out": session::sign_out(&service)}))
        }
        // The account's sign-in for a library's picture, which the
        // application asks for itself (mitcad#7304).
        "picture_sign_in" => {
            let service = service_of(command)?;
            let bearer = if crate::community::has_account(&service) {
                Some(session::access_token(
                    &service,
                    optional(command, "refused"),
                )?)
            } else {
                None
            };
            Ok(json!({"bearer": bearer}))
        }
        // Browsing (Open from MitCad Cloud, New Project).
        "browse" => browse(&service_of(command)?),
        "children" => {
            let service = service_of(command)?;
            let id = text(command, "id")?;
            let items = session::with_api(&service, |api| api.children(id))?;
            Ok(json!({"items": items}))
        }
        "open" => open(command, control),
        "create_project" => create_project(command, control),
        // Live events.
        "watch" => {
            events::watch(&service_of(command)?, &strings(command, "resource_ids"))?;
            Ok(json!({}))
        }
        "events" => Ok(json!(events::poll(&service_of(command)?))),
        "unwatch" => {
            events::stop(&service_of(command)?);
            Ok(json!({}))
        }
        // A working copy.
        "status" => {
            let copy = copy_of(command)?;
            let mut value = workcopy::status_json(&copy);
            value["signed_in"] = json!(session::account_id(&copy.service()?).is_some());
            Ok(value)
        }
        "file" => file_info(command),
        // The Projects panel's row (as core/vcs's project_tree).
        "project_tree" => Ok(workcopy::tree_json(&copy_of(command)?)),
        "save" => {
            let mut copy = copy_of(command)?;
            let paths = strings(command, "paths");
            // What the design's file was as the window wrote over it
            // (mitcad#6895).
            let saved = match (command.get("from").and_then(Value::as_str), &paths[..]) {
                (None, _) => copy.save(&paths)?,
                (Some(from), [path]) => copy.save_over(path, from)?,
                (Some(_), _) => {
                    return Err(CloudError::invalid(
                        "from tells what one file was: give one path with it",
                    ));
                }
            };
            // A chat conversation saved in a design file of the folder,
            // kept in a copy outside the project (mitcad#3620).
            let mut answer =
                json!({"queued": saved.queued, "status": workcopy::status_json(&copy)});
            if !saved.kept.is_empty() {
                answer["kept"] = json!(saved.kept);
            }
            Ok(answer)
        }
        "upload" => {
            let mut copy = copy_of(command)?;
            let client = client_name(command);
            let uploaded =
                session::with_api(&copy.service()?, |api| copy.upload(api, control, &client))?;
            Ok(json!({"uploaded": uploaded, "status": workcopy::status_json(&copy)}))
        }
        "pull" => {
            let mut copy = copy_of(command)?;
            let pulled = session::with_api(&copy.service()?, |api| copy.pull(api, control))?;
            Ok(json!({"pulled": pulled, "status": workcopy::status_json(&copy)}))
        }
        "resolve" => {
            let mut copy = copy_of(command)?;
            let choice: Choice =
                serde_json::from_value(json!(text(command, "choice")?)).map_err(|_| {
                    CloudError::invalid(
                        "not a choice: keep_mine, take_theirs, save_copy or keep_local",
                    )
                })?;
            let path = text(command, "path")?.to_owned();
            // How many saves the user was asked about (mitcad#6838).
            let asked = command.get("saves").and_then(Value::as_u64);
            let resolved = session::with_api(&copy.service()?, |api| {
                copy.resolve(api, &path, choice, asked)
            })?;
            Ok(json!({"resolved": resolved, "status": workcopy::status_json(&copy)}))
        }
        "lock" | "lock_acquire" | "lock_release" | "lock_request" | "lock_answer"
        | "lock_withdraw" | "lock_take_over" => lock_command(name, command),
        "access" | "grant_add" | "grant_remove" => rights::command(name, command),
        "usage" => {
            let copy = copy_of(command)?;
            let space = copy.state.space_id.clone();
            let usage = session::with_api(&copy.service()?, |api| api.space_usage(&space))?;
            Ok(json!(usage))
        }
        // Feedback and bug reports (mitcad#1961).
        name if name.starts_with("feedback_") => crate::feedback::command(name, command, control),
        // The app as an identity (mitcad-cloud#36).
        "installation_register"
        | "installation_resume"
        | "notices"
        | "notices_read"
        | "web_link" => crate::identity::command(name, command, control),
        // The community's gallery and the fork (mitcad#2335).
        "community" | "publications" | "community_projects" | "publication"
        | "publication_file" | "publication_fork" => crate::community::command(name, command),
        // A draft's thumbnail: its project's own picture (mitcad#3997).
        "project_picture" => crate::community::command(name, command),
        // The spaces and reorganizing in them (mitcad#2336).
        "spaces" | "resource_rename" | "resource_move" | "folder_create" | "resource_delete"
        | "resource_private" | "resource_tags" | "tags_suggest" | "resource_restore" => {
            crate::spaces::command(name, command)
        }
        // A project's description (mitcad#2387).
        "resource_description" => crate::spaces::command(name, command),
        // Publishing a project and its public page (mitcad#2363).
        "publish" | "project_public" => crate::publish::command(name, command),
        "download_copy" => download_copy(command, control),
        // The account's activity on its own things (mitcad#2347).
        "activity" | "activity_read" => crate::activity::command(name, command),
        // Insert from Community: a part in the cache (mitcad#2360).
        "publication_part" => crate::community_parts::command(command, control),
        // Open from the Community: the same cache, without a fork or an
        // account (mitcad#2983).
        "publication_open" => crate::community_open::command(command, control),
        // MitCad links (mitcad#2403): read strictly, then what they open.
        "link_parse" | "link_target" | "link_file" | "link_version" => {
            crate::link::command(name, command, control)
        }
        // What became of a link the web page handed over (mitcad#2460).
        "link_handoff" => crate::link::command(name, command, control),
        // Tutorial courses of MitCad Cloud (mitcad#2401).
        "tutorial_courses" | "tutorial_course_install" | "tutorial_courses_update" => {
            crate::tutorial::command(name, command, control)
        }
        // The Community library: the tree, the catalogue, review states,
        // versions sent and fetched (mitcad#2776).
        "community_groups"
        | "library_components"
        | "library_info"
        | "my_libraries"
        | "library_placement"
        | "library_changes"
        | "library_views"
        | "library_submit"
        | "community_library_fetch" => crate::libraries::command(name, command, control),
        // The piping libraries that the account may download (mitcad#7161).
        "piping_libraries" => crate::piping::command(command, control),
        // The application's settings through sync profiles (mitcad#1959).
        name if name.starts_with("settings_") => crate::settings::command(name, command),
        // Votes on and reports of its components (mitcad#1962).
        "library_component" | "library_component_vote" | "library_component_report" => {
            crate::library_votes::command(name, command)
        }
        // A trial version's channel (mitcad#5973).
        "trial_manifest" | "trial_consent" | "trial_link" => crate::trials::command(name, command),
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

fn browse(service: &Service) -> Result<Value> {
    let (spaces, shared) = session::with_api(service, |api| Ok((api.spaces()?, api.shared()?)))?;
    let info = session::info(service);
    Ok(json!({"account": info.account, "spaces": spaces, "shared": shared}))
}

/// Opens a project or a file shared alone into `dir`: a new working copy
/// there (or the one there already), brought up to the newest versions.
fn open(command: &Value, control: Option<&Control>) -> Result<Value> {
    let service = service_of(command)?;
    let id = text(command, "id")?;
    let dir = PathBuf::from(text(command, "dir")?);
    let mut copy = session::with_api(&service, |api| {
        let resource = api.resource(id)?;
        if !resource.access.is_some_and(Role::can_read) {
            return Err(CloudError::new(
                ErrorClass::Forbidden,
                "you cannot open it: no access",
            ));
        }
        let space_id = resource.space_id.clone().unwrap_or_default();
        let space = api.spaces()?.into_iter().find(|space| space.id == space_id);
        let (space_name, space_kind) = space.map_or_else(
            || (String::new(), String::new()),
            |space| (space.name, space.kind),
        );
        match resource.kind {
            ResourceKind::Project => workcopy::init(
                &dir,
                Origin {
                    service: &service,
                    space_id: &space_id,
                    space_name: &space_name,
                    space_kind: &space_kind,
                    project_id: Some(&resource.id),
                    project_name: &resource.name,
                    role: resource.access,
                    license: resource.licence.clone(),
                },
            ),
            ResourceKind::File => {
                let mut copy = workcopy::init(
                    &dir,
                    Origin {
                        service: &service,
                        space_id: &space_id,
                        space_name: &space_name,
                        space_kind: &space_kind,
                        project_id: None,
                        project_name: resource.name.rsplit('/').next().unwrap_or(&resource.name),
                        role: resource.access,
                        license: None,
                    },
                )?;
                if !copy.state.files.contains_key(&resource.name) {
                    copy.state.files.insert(
                        resource.name.clone(),
                        workcopy::FileEntry {
                            file_id: resource.id.clone(),
                            version_id: None,
                            number: 0,
                            content_sha256: String::new(),
                            size: 0,
                            role: resource.access,
                            author_name: None,
                            saved_at: None,
                        },
                    );
                }
                Ok(copy)
            }
            _ => Err(CloudError::invalid(
                "only a project or a file can be opened",
            )),
        }
    })?;
    let pulled = session::with_api(&service, |api| copy.pull(api, control))?;
    // A lone file's entry before its first download has no version.
    copy.drop_files_without_version()?;
    Ok(
        json!({"root": copy.root.to_string_lossy(), "pulled": pulled,
              "status": workcopy::status_json(&copy)}),
    )
}

/// Download a Copy… (mitcad#2336): a project opened into a new or empty
/// folder, then made a plain local project (its MitCad Cloud state
/// removed), which nothing uploads.
pub(crate) fn download_copy(command: &Value, control: Option<&Control>) -> Result<Value> {
    let dir = PathBuf::from(text(command, "dir")?);
    if dir.exists() && std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some()) {
        return Err(CloudError::invalid("the folder for the copy is not empty"));
    }
    let mut answer = open(command, control)?;
    let root = PathBuf::from(answer["root"].as_str().unwrap_or_default());
    crate::spaces::detach(&root)?;
    answer["status"] = Value::Null;
    answer["copy"] = json!(true);
    Ok(answer)
}

/// A new project in a space root or folder; `dir` becomes its working
/// copy. With `upload_existing`, the designs already in `dir` (a local
/// project moved to MitCad Cloud, its newest versions) are uploaded.
/// Only designs and the `.mitcad/` folder's own files go; every other
/// file stays, and a `source` without a design is refused (mitcad#2467).
/// `private` keeps it private (Pro, or an organisation's space). With
/// `source` and `part` (mitcad#2336, Move to MitCad Cloud split into a
/// project per folder) only that top-level folder of the source is
/// copied, as the project's top; `part` "/" takes the files at the
/// source's top alone. With `design` (mitcad#2470, Publish Design to
/// MitCad Cloud) a copy of that one design file, with the B-rep files it
/// refers to, is the new project's only design; its own folder and
/// project stay as they are.
fn create_project(command: &Value, control: Option<&Control>) -> Result<Value> {
    let service = service_of(command)?;
    let parent = text(command, "parent_id")?;
    let name = text(command, "name")?.trim();
    if name.is_empty() || name.len() > 200 || name.contains('/') {
        return Err(CloudError::invalid(
            "the project needs a name without a slash",
        ));
    }
    let dir = PathBuf::from(text(command, "dir")?);
    // The service's field is `licence` (an SPDX id); "license" is taken too.
    let license = optional(command, "licence")
        .or_else(|| optional(command, "license"))
        .map(str::to_owned);
    let source = optional(command, "source").map(PathBuf::from);
    let part = optional(command, "part").map(str::to_owned);
    if let Some(part) = &part {
        if source.is_none() {
            return Err(CloudError::invalid("a part is moved from a \"source\""));
        }
        workcopy::check_part(part)?;
    }
    // One design published as a project of its own (mitcad#2470): read
    // before anything is made in MitCad Cloud.
    let design = match optional(command, "design") {
        Some(_) if source.is_some() => {
            return Err(CloudError::invalid(
                "a project is made from a \"source\" or a \"design\", not both",
            ));
        }
        // The design's instructions for AI assistants (mitcad#5776) and its
        // Notebook (mitcad#8137) only when the publisher chose them.
        Some(path) => Some(workcopy::read_design(
            Path::new(path),
            flag(command, "design_instructions"),
            flag(command, "notebook"),
        )?),
        None => None,
    };
    // The project's instructions for AI assistants (mitcad#5776), the text
    // the publisher saw and chose; none when left out.
    let project_instructions = optional(command, "project_instructions")
        .map(mitcad_model::normalized_instructions)
        .filter(|text| !text.is_empty());
    if project_instructions.is_some() && design.is_none() {
        return Err(CloudError::invalid(
            "the project's instructions go only with a published design",
        ));
    }
    if let Some(text) = &project_instructions {
        mitcad_model::check_instructions(text).map_err(CloudError::invalid)?;
    }
    if design.is_some()
        && dir.exists()
        && std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some())
    {
        return Err(CloudError::invalid(
            "the folder for the new project is not empty",
        ));
    }
    let private = flag(command, "private");
    let upload_existing = flag(command, "upload_existing") || source.is_some() || design.is_some();
    if !upload_existing
        && dir.exists()
        && std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some())
    {
        return Err(CloudError::invalid(
            "the folder for the new project is not empty",
        ));
    }
    // Move with all saved history: read here, before anything is made.
    let mut history = None;
    if let Some(source) = &source {
        if !source.join(mitcad_model::file::PROJECT_MARKER).is_file() {
            return Err(CloudError::invalid(
                "the folder to move is not a MitCad project",
            ));
        }
        if dir.exists() && std::fs::read_dir(&dir).is_ok_and(|mut d| d.next().is_some()) {
            return Err(CloudError::invalid(
                "the folder for the new project is not empty",
            ));
        }
        // Only designs go (mitcad#2467): a project without one is refused
        // before anything is made in MitCad Cloud.
        if !workcopy::has_design(source, part.as_deref()) {
            return Err(CloudError::invalid(
                "the project has no designs to move: only designs go to MitCad Cloud",
            ));
        }
        // A saved version that holds a chat conversation (mitcad#3289) or
        // lacks data its design refers to is refused before anything is
        // made in MitCad Cloud, a part's too (mitcad#6461).
        if optional(command, "history") == Some("all") {
            let saved = match &part {
                Some(part) => workcopy::part_history(source, part)?,
                None => workcopy::local_history(source, &workcopy::scan(source))?,
            };
            workcopy::refuse_conversations(&saved)?;
            history = Some(saved);
        }
    }
    let (project, space) = session::with_api(&service, |api| {
        let parent_resource = api.resource(parent)?;
        let space_id = parent_resource
            .space_id
            .clone()
            .unwrap_or_else(|| parent_resource.id.clone());
        let space = api.spaces()?.into_iter().find(|space| space.id == space_id);
        let project = api.create_project_private(parent, name, license.as_deref(), private)?;
        Ok((project, space))
    })?;
    let (space_name, space_kind) = space.as_ref().map_or((String::new(), String::new()), |s| {
        (s.name.clone(), s.kind.clone())
    });
    let mut copy = workcopy::init(
        &dir,
        Origin {
            service: &service,
            space_id: project.space_id.as_deref().unwrap_or_default(),
            space_name: &space_name,
            space_kind: &space_kind,
            project_id: Some(&project.id),
            project_name: &project.name,
            role: project.access.or(Some(Role::Manager)),
            // As the service recorded it.
            license: project.licence.clone().or_else(|| license.clone()),
        },
    )?;
    // Move to MitCad Cloud: the local project's designs (newest versions)
    // and its B-rep store are copied; the local folder stays as it is.
    if let Some(source) = &source {
        match &part {
            Some(part) => workcopy::copy_part(source, &dir, part)?,
            None => workcopy::copy_project(source, &dir)?,
        }
    }
    // Publish Design: the design's copy alone (mitcad#2470).
    if let Some(design) = &design {
        workcopy::write_design(design, &dir)?;
    }
    // The project's instructions the publisher chose (mitcad#5776), in the
    // new project's marker; the source project stays as it is.
    if let Some(text) = &project_instructions {
        workcopy::write_project_instructions(&dir, text)?;
    }
    let paths = if upload_existing {
        workcopy::scan(&dir)
    } else {
        vec![mitcad_model::file::PROJECT_MARKER.to_owned()]
    };
    // The files copied from a local project or a published design: the
    // files they came from keep their saved conversations. A folder made a
    // project (`upload_existing`): its designs keep theirs in copies
    // outside the project (mitcad#3620).
    let (mut queued, kept) = if source.is_some() || design.is_some() {
        (copy.save_copies(&paths)?, Vec::new())
    } else {
        let saved = copy.save(&paths)?;
        (saved.queued, saved.kept)
    };
    let client = client_name(command);
    // Move with all saved history: every saved version, oldest first, before
    // the folder's own files, which wait already: an interrupted move goes on
    // at the next upload (mitcad#6491).
    let mut history_versions = 0;
    let mut uploaded = Uploaded::default();
    let mut stopped = None;
    if let (Some(source), Some(history)) = (&source, &history) {
        copy.begin_history(source, part.as_deref(), history)?;
        stopped = session::with_api(&service, |api| {
            copy.upload_history(api, history, control, &client)
        })
        .err();
        history_versions = copy.state.history.as_ref().map_or(0, |h| h.stored);
        // Files whose newest saved version is what the folder holds are done.
        queued.retain(|path| copy.state.queue.iter().any(|w| w.path == *path));
    }
    if stopped.is_none() {
        match session::with_api(&service, |api| copy.upload(api, control, &client)) {
            Ok(sent) => uploaded = sent,
            Err(error) => stopped = Some(error),
        }
    }
    // The project is made: a move that stopped is no failure, its working
    // copy holds what waits.
    match stopped {
        Some(error) if source.is_some() => uploaded.stopped = Some(error),
        Some(error) => return Err(error),
        None => {}
    }
    let mut answer = json!({"root": copy.root.to_string_lossy(), "project": project,
                            "queued": queued, "history_versions": history_versions,
                            "uploaded": uploaded, "status": workcopy::status_json(&copy)});
    if !kept.is_empty() {
        answer["kept"] = json!(kept);
    }
    Ok(answer)
}

fn file_info(command: &Value) -> Result<Value> {
    let copy = copy_of(command)?;
    let path = copy.relative(text(command, "path")?)?;
    let entry = copy.state.files.get(&path);
    let waiting = copy.state.queue.iter().find(|w| w.path == path);
    // Linked designs whose files the user cannot read (A7): shown as
    // saved, never updated or opened.
    let linked_no_access: Vec<String> = std::fs::read(copy.root.join(&path))
        .ok()
        .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
        .map(|design| {
            let mut links = Vec::new();
            linked_paths(&design, &mut links);
            let folder = path.rsplit_once('/').map_or("", |(dir, _)| dir);
            links
                .into_iter()
                .filter_map(|link| resolve_link(folder, &link))
                .filter(|target| copy.state.no_access.contains_key(target))
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "linked_no_access": linked_no_access,
        "path": path,
        "in_cloud": entry.is_some(),
        "no_access": copy.state.no_access.contains_key(&path),
        "file_id": entry.map(|e| e.file_id.clone()).or_else(|| copy.state.no_access.get(&path).cloned()),
        "role": entry.and_then(|e| e.role).or(copy.state.role),
        "number": entry.map(|e| e.number),
        "author_name": entry.and_then(|e| e.author_name.clone()),
        "saved_at": entry.and_then(|e| e.saved_at.clone()),
        "waiting": waiting,
    }))
}

/// The paths of a design's external links (objects with `path` and
/// `digest`, as the model writes them).
fn linked_paths(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let (Some(Value::String(path)), Some(Value::String(_))) =
                (map.get("path"), map.get("digest"))
            {
                out.push(path.clone());
            }
            for child in map.values() {
                linked_paths(child, out);
            }
        }
        Value::Array(items) => {
            for child in items {
                linked_paths(child, out);
            }
        }
        _ => {}
    }
}

/// A link's path relative to the design's folder as a project path, or
/// None when it leaves the project or is absolute.
fn resolve_link(folder: &str, link: &str) -> Option<String> {
    let link = link.replace('\\', "/");
    if link.starts_with('/') || link.contains(':') {
        return None;
    }
    let mut parts: Vec<&str> = folder.split('/').filter(|p| !p.is_empty()).collect();
    for part in link.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            name => parts.push(name),
        }
    }
    Some(parts.join("/"))
}

fn lock_command(name: &str, command: &Value) -> Result<Value> {
    let copy = copy_of(command)?;
    let service = copy.service()?;
    let file = copy.file_id(text(command, "path")?)?;
    let me = session::account_id(&service);
    let state = session::with_api(&service, |api| match name {
        "lock" => api.lock(&file),
        "lock_acquire" => api.acquire_lock(&file, &client_name(command), flag(command, "idle")),
        "lock_release" => {
            api.release_lock(&file, optional(command, "hand_to"), flag(command, "force"))
        }
        "lock_request" => api.request_lock(&file, optional(command, "message").unwrap_or("")),
        "lock_answer" => api.answer_lock_request(
            &file,
            text(command, "request_id")?,
            text(command, "answer")?,
            optional(command, "message").unwrap_or(""),
        ),
        "lock_withdraw" => {
            api.withdraw_lock_request(&file, text(command, "request_id")?)?;
            api.lock(&file)
        }
        // A Manager takes over a stale (or any) lock: removed, then taken.
        _ => {
            api.release_lock(&file, None, true)?;
            api.acquire_lock(&file, &client_name(command), false)
        }
    })?;
    let mine = state
        .lock
        .as_ref()
        .is_some_and(|lock| Some(&lock.holder_id) == me.as_ref());
    let role = copy
        .state
        .files
        .values()
        .find(|e| e.file_id == file)
        .and_then(|e| e.role)
        .or(copy.state.role);
    Ok(json!({"lock_state": state, "mine": mine, "account_id": me, "role": role}))
}
