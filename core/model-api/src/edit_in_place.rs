// SPDX-License-Identifier: MIT
//! Edit in Place (mitcad#2321, `reference/linked-designs.md` "Edit in Place"): a linked
//! component edited inside the assembly that holds it. Two documents take
//! part, so the start and the end are functions of both, not commands of
//! one: [`begin_edit_in_place`] shows the holder's assembly around the
//! linked design's own document, and [`finish_edit_in_place`] ends it
//! and lets the holder take explicitly saved bodies in one undo step. While
//! the design is edited in place, every command it runs freezes what it
//! refers to in the assembly ([`run_command`]) and its answer says so
//! (`in_place_notices`); the `document` query tells the mode (`in_place`).

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, DocumentCrateOps, parse, read_json};
use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;

/// What [`in_place_target`] reads.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    /// The linked component in the holder.
    component: ComponentUid,
    /// The holder's folder, which its links are followed from; the folder it
    /// was read from when left out.
    #[serde(default)]
    base: Option<PathBuf>,
    /// To open the design, not to edit it in place.
    #[serde(default)]
    open: bool,
}

/// Which design's file [`begin_edit_in_place`] of `component` is to be given
/// (mitcad#7205), or, with `open`, which one Open Linked Design opens: the
/// design the component is linked from, or, for a component inside a design
/// linked with its components, the one that owns it, through as many linked
/// designs as it takes; their files are read. `request`: `component` (the
/// holder's), `base` (the holder's folder), `open`. The answer: `component`
/// (the holder's component that stands for the design), `file` (the
/// design's; it need not be there), `through` (the files of the linked
/// designs between, the outermost first). To edit it, a design that cannot
/// be followed is refused with its file and the reason.
pub fn in_place_target<K: Kernel>(holder: &Document<K>, request: &str) -> Result<String, ApiError> {
    let target: Target = parse(read_json(request)?, "edit in place")?;
    let found = holder.in_place_target(target.component, target.base.as_deref(), target.open)?;
    let through: Vec<String> = found
        .through
        .iter()
        .map(|f| f.to_string_lossy().into_owned())
        .collect();
    Ok(json!({
        "component": found.component,
        "file": found.file.to_string_lossy(),
        "through": through,
    })
    .to_string())
}

/// What [`begin_edit_in_place`] reads.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Begin {
    /// The linked component in the holder.
    component: ComponentUid,
    /// The holder's name as the user knows it (its file's name).
    #[serde(default)]
    holder: Option<String>,
    /// The holder's file: projections made with Link to Assembly record it
    /// (mitcad#3496); without it they cannot be made.
    #[serde(default)]
    path: Option<PathBuf>,
}

/// What [`finish_edit_in_place`] reads.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Finish {
    /// The linked component in the holder.
    component: ComponentUid,
    /// The holder's folder, which its link is followed from; the folder it
    /// was read from when left out.
    #[serde(default)]
    base: Option<PathBuf>,
    #[serde(default)]
    discard: bool,
    #[serde(default)]
    keep_pending: bool,
}

/// Starts editing `linked`, the design of a linked component of `holder`,
/// in place (mitcad#2321): `linked` shows the assembly around the
/// component in a read-only component of its own and has its root active,
/// without an undo step. `request`: `component` (the holder's linked
/// component), `holder` (its name in the messages; the holder's root name
/// when left out), `path` (the holder's file, which projections made with
/// Link to Assembly record, mitcad#3496). The answer: `component`, `name` (its name in the
/// holder), `context` (the component that shows the assembly in
/// `linked`), `occurrence` (its occurrence), `feature` (its base feature,
/// null without other bodies), `bodies` (the assembly's bodies there),
/// `active` (the component active in `linked`: its root, or, for a
/// component inside a design linked with its components, the design's own
/// component it stands for, mitcad#3657). `linked` is the design
/// [`in_place_target`] names.
pub fn begin_edit_in_place<K: Kernel>(
    linked: &mut Document<K>,
    holder: &Document<K>,
    request: &str,
) -> Result<String, ApiError> {
    let begin: Begin = parse(read_json(request)?, "edit in place")?;
    let folder = begin.path.as_deref().and_then(Path::parent);
    let mut context = holder.in_place_context_from(begin.component, folder)?;
    context.file = begin.path;
    let label = begin
        .holder
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| holder.assembly().root_name.clone());
    let mode = linked.begin_in_place(context, &label)?;
    let bodies: Vec<String> = mode
        .feature
        .map(|f| {
            linked
                .component_bodies(mode.component)
                .into_iter()
                .filter(|b| b.feature == f)
                .map(|b| b.to_string())
                .collect()
        })
        .unwrap_or_default();
    Ok(json!({
        "component": begin.component,
        "name": mode.name,
        "context": mode.component,
        "occurrence": mode.occurrence,
        "feature": mode.feature,
        "bodies": bodies,
        "active": linked.active_component(),
    })
    .to_string())
}

/// Ends editing `linked` in place (mitcad#2321): the assembly around it
/// goes, without an undo step; when it changed in the mode, `holder`'s
/// linked component takes its bodies as Update Link takes a file, one undo
/// step `Edit in Place <name>`, its link recording the file's digest when
/// `linked` is saved (else the one it had). `request`: `component`,
/// `base` (the holder's folder). The answer: `changed` (the design changed
/// in the mode), `saved` (its file holds it), `updated` (the components
/// that took it), `messages` (a line each, as Update Link's), `label` (the
/// holder's undo step, null without one).
pub fn finish_edit_in_place<K: Kernel>(
    holder: &mut Document<K>,
    linked: &mut Document<K>,
    request: &str,
) -> Result<String, ApiError> {
    let finish: Finish = parse(read_json(request)?, "edit in place")?;
    if finish.discard {
        linked.discard_in_place_changes()?;
    } else if linked.is_modified() && !finish.keep_pending {
        return Err(ApiError(
            "Save or discard the pending source edits before finishing.".to_owned(),
        ));
    }
    let changed = linked.end_in_place()?;
    let saved = !linked.is_modified();
    if !changed || !saved {
        return Ok(json!({
            "changed": changed, "saved": saved, "updated": [], "messages": [], "label": null,
        })
        .to_string());
    }
    let taken = holder.take_in_place_edit(finish.component, finish.base.as_deref())?;
    let label = (!taken.updated.is_empty()).then(|| holder.undo_label().map(str::to_owned));
    Ok(json!({
        "changed": true,
        "saved": saved,
        "updated": taken.updated,
        "messages": taken.messages,
        "label": label.flatten(),
    })
    .to_string())
}

/// The commands that work on the undo and redo steps themselves, or read
/// whether there is a step to redo (Redo typed on the drafting command
/// line): they need Redo where it is while they run.
const ON_THE_STEPS: [&str; 5] = [
    "begin_command",
    "restore_command",
    "discard_command",
    "merge_undo",
    "drafting_command_line",
];

/// Runs one command. In a design edited in place (mitcad#2321) what it
/// refers to in the assembly is then frozen in its undo step, with a line
/// in words for each in `frozen`. All or nothing (mitcad#6784): when that
/// is refused (a joint to the assembly) or stopped by a cancel, the design,
/// Undo and Redo are as before the command. Undo and redo freeze nothing:
/// their states were frozen when made.
pub(crate) fn run_command<K: Kernel>(
    doc: &mut Document<K>,
    command: Value,
    frozen: &mut Vec<String>,
) -> Result<Value, ApiError> {
    if doc.in_place_mode().is_none() {
        return doc.run_command(command);
    }
    let name = command.get("cmd").and_then(Value::as_str);
    // Nor do poses, which refer to nothing; the Redo steps they leave stay
    // (mitcad#7378).
    if matches!(
        name,
        Some("undo" | "redo" | "pose_occurrences" | "undo_pose" | "redo_pose")
    ) {
        return doc.run_command(command);
    }
    let on_the_steps = name.is_some_and(|name| ON_THE_STEPS.contains(&name));
    let run = |doc: &mut Document<K>| -> Result<Value, ApiError> {
        let answer = doc.run_command(command)?;
        frozen.extend(doc.freeze_in_place_picks()?);
        Ok(answer)
    };
    if on_the_steps {
        run(doc)
    } else {
        doc.taken_back_if_failed(run)
    }
}

/// Lists what the commands froze ([`run_command`]) in `in_place_notices` of
/// their answer, the last one of an array.
pub(crate) fn add_notices(result: &mut Value, frozen: Vec<String>) {
    if frozen.is_empty() {
        return;
    }
    let target = match result {
        Value::Array(results) => results.last_mut(),
        value => Some(value),
    };
    if let Some(Value::Object(answer)) = target {
        // After the lines the command gave itself (Link to Assembly,
        // mitcad#3496).
        match answer.get_mut("in_place_notices") {
            Some(Value::Array(lines)) => lines.extend(frozen.into_iter().map(Value::String)),
            _ => {
                answer.insert("in_place_notices".to_owned(), json!(frozen));
            }
        }
    }
}

/// The `document` query's `in_place` while the design is edited in place
/// (mitcad#2321): `holder`, `name`, `context`, `occurrence`, `feature`;
/// null otherwise.
pub(crate) fn mode_json<K: Kernel>(doc: &Document<K>) -> Value {
    match doc.in_place_mode() {
        Some(mode) => json!({
            "holder": mode.holder,
            "name": mode.name,
            "context": mode.component,
            "occurrence": mode.occurrence,
            "feature": mode.feature,
        }),
        None => Value::Null,
    }
}
