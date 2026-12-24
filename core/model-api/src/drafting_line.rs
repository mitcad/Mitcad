// SPDX-License-Identifier: MIT
//! The drafting command line on a drawing's spaces (mitcad#4735;
//! `reference/drafting.md` "2D drafting", "The command line as a JSON command"): the
//! command `drafting_command_line` gives the design's command line one
//! input (typed text, a point, a selection, an option, Enter, Esc, Back,
//! Repeat) on a drawing's model space or a sheet's paper space, so that a
//! person typing, MCP and the CLI run the same drafting commands;
//! `drafting_aliases` reads the user's alias file and
//! `drafting_hatch_patterns` the user's hatch pattern file (mitcad#4746);
//! the query `drafting_commands` lists the commands with their aliases.
//!
//! Typed coordinates are read in the current user coordinate system of
//! the place a command runs in (mitcad#4902): the model space, a sheet's
//! paper space, or with `view` a model space viewport of the sheet (its
//! command runs in the model space, in the viewport's UCS).
//!
//! Each input that changes the drawing is an undo step; when the command
//! ends (finished, Esc, another started) its steps are merged into one,
//! named after it (`Line in the model space of Drawing1`). The command line
//! is the design's, kept beside the document (a side cache): a command runs
//! on one drawing at a time, and anything else that changes the design
//! while it runs (another command, Undo) ends it, what it did staying.

use std::sync::{Arc, Mutex, MutexGuard};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::clipboard::Clip;
use mitcad_model::drafting::command::{
    Ask, CommandLine, Input, PlotRequest, PlotScope, Registry, Response, SnapOverride, Ucs,
    ViewChange,
};
use mitcad_model::drafting::hatch::library;
use mitcad_model::drafting::named_views::ViewWindow;
use mitcad_model::drafting::select::Selection;
use mitcad_model::drafting::xref::XrefFiles;
use mitcad_model::drafting::{Drafting, SpaceId, UcsPlace};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::DrawingUid;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingLineCommand {
        "drafting_command_line" => Run {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): a command typed now starts in its paper
            /// space; else in the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// A model space viewport of the sheet, by its view's id
            /// (mitcad#4902): a command typed now runs in the model space
            /// through it, in its user coordinate system.
            #[serde(default)]
            view: Option<u32>,
            /// One input, as `reference/drafting.md` "The command line" writes it.
            input: Input,
            /// A clip for the paste commands (mitcad#4750), given before
            /// the input: the system clipboard's drafting entities, as a
            /// copy in this or another design gave them.
            #[serde(default)]
            clipboard: Option<Value>,
            /// The design's folder (mitcad#4755; empty for a design not
            /// saved yet): given, the external reference commands may read
            /// drawing files, relative paths against it. File IO: the app
            /// gives it, an external client cannot.
            #[serde(default)]
            base: Option<String>,
            /// Drawing files open in the app's tabs with changes not saved
            /// (mitcad#5215): Edit Reference refuses a reference of one.
            #[serde(default)]
            unsaved: Vec<String>,
            /// What the view shows of the space the input is for
            /// (mitcad#5226), two opposite corners in its coordinates:
            /// the window View's Save saves.
            #[serde(default)]
            shown: Option<[[f64; 2]; 2]>,
        },
        "drafting_aliases" => Aliases {
            /// The user's alias file: a line `alias, command` each, over
            /// the classic aliases.
            text: String,
        },
        "drafting_hatch_patterns" => HatchPatterns {
            /// The user's hatch pattern file (mitcad#4746), a `.pat`
            /// definition file: its patterns are found before MitCad's own
            /// of the same name.
            text: String,
        },
    }
}

/// The design's command line, beside the document.
#[derive(Default)]
pub(crate) struct DraftingLines(Mutex<Option<Session>>);

/// The command line and what the model keeps of its running command.
struct Session {
    line: CommandLine,
    /// The drawing and the sheet (None: the model space) its running
    /// command runs on.
    drawing: Option<DrawingUid>,
    sheet: Option<usize>,
    /// The model space viewport (its view's id) its running command runs
    /// through (mitcad#4902).
    viewport: Option<u32>,
    /// The undo depth before the running command's first change: its
    /// steps after it are merged into one when it ends.
    depth: Option<usize>,
    /// The running command's undo label.
    label: String,
    /// Whether a transparent command runs during it.
    transparent: bool,
    /// The design's revision after the command line's last input.
    revision: Option<u64>,
    /// The drawing and sheet the selection is of (mitcad#4739).
    selected_on: Option<(DrawingUid, Option<usize>)>,
    /// The design's revision when the selection was last checked against
    /// its space.
    selection_revision: Option<u64>,
}

impl Default for Session {
    fn default() -> Self {
        Session {
            line: CommandLine::new(Registry::standard()),
            drawing: None,
            sheet: None,
            viewport: None,
            depth: None,
            label: String::new(),
            transparent: false,
            revision: None,
            selected_on: None,
            selection_revision: None,
        }
    }
}

fn lock(lines: &DraftingLines) -> MutexGuard<'_, Option<Session>> {
    match lines.0.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// The commands as the query and `drafting_aliases` give them.
fn commands_json(registry: &Registry) -> Value {
    let commands: Vec<Value> = registry
        .defs()
        .iter()
        .map(|d| {
            json!({
                "id": d.id,
                "name": d.name,
                "aliases": registry.aliases_of(d.id),
                "transparent": d.transparent,
            })
        })
        .collect();
    Value::Array(commands)
}

/// Runs `drafting_command_line`, `drafting_aliases` or
/// `drafting_hatch_patterns`.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingLineCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingLineCommand::Run {
            drawing,
            sheet,
            view,
            input,
            clipboard,
            base,
            unsaved,
            shown,
        } => {
            if let Some(clip) = clipboard {
                set_clipboard(doc, clip)?;
            }
            set_files(doc, base.as_deref(), &unsaved);
            set_shown(doc, shown);
            run_input(doc, &drawing, sheet, view, input)
        }
        DraftingLineCommand::Aliases { text } => {
            let lines = doc.side_cache::<DraftingLines>();
            let mut guard = lock(&lines);
            let session = guard.get_or_insert_with(Session::default);
            // The classic aliases again, then the file's over them.
            *session.line.registry_mut() = Registry::standard();
            let problems = session.line.registry_mut().read_alias_file(&text);
            Ok(json!({
                "problems": problems,
                "commands": commands_json(session.line.registry()),
            }))
        }
        DraftingLineCommand::HatchPatterns { text } => Ok(hatch_patterns(&text)),
    }
}

/// Runs `drafting_hatch_patterns` (mitcad#4746): the user's pattern file
/// replaces the one read before. What could not be read (`problems`, a
/// line each in words), the user's patterns (`user`) and every pattern
/// name there is now (`patterns`).
fn hatch_patterns(text: &str) -> Value {
    let problems = library::set_user_patterns(text);
    let patterns = library::names();
    let user: Vec<&String> = patterns
        .iter()
        .filter(|n| library::find(n).is_some_and(|(_, user)| user))
        .collect();
    json!({
        "problems": problems,
        "user": user,
        "patterns": patterns,
    })
}

/// Gives the command line a clip (mitcad#4750), refused in words when it
/// holds no drafting entities.
fn set_clipboard<K: Kernel>(doc: &Document<K>, clip: Value) -> Result<(), ApiError> {
    let clip = Clip::from_json(clip).map_err(ApiError)?;
    let lines = doc.side_cache::<DraftingLines>();
    let mut guard = lock(&lines);
    let session = guard.get_or_insert_with(Session::default);
    session.line.set_clipboard(Some(Arc::new(clip)));
    Ok(())
}

/// Lets the external reference commands read drawing files against the
/// design's folder `base` (mitcad#4755), or none without it; `unsaved`
/// the drawing files open in the app with changes not saved (mitcad#5215).
fn set_files<K: Kernel>(doc: &Document<K>, base: Option<&str>, unsaved: &[String]) {
    let files = base.map(|b| XrefFiles {
        folder: (!b.trim().is_empty())
            .then(|| std::path::absolute(b.trim()).unwrap_or_else(|_| b.trim().into())),
        unsaved: unsaved.iter().map(std::path::PathBuf::from).collect(),
        // Insert's blocks of a MitCad design (mitcad#5810).
        designs: Some(super::drafting_blocks::design_reader()),
    });
    let lines = doc.side_cache::<DraftingLines>();
    let mut guard = lock(&lines);
    let session = guard.get_or_insert_with(Session::default);
    session.line.set_files(files);
}

/// Tells the command line what the view shows (mitcad#5226), by two
/// opposite corners; none when the caller does not say.
fn set_shown<K: Kernel>(doc: &Document<K>, shown: Option<[[f64; 2]; 2]>) {
    let window = shown.and_then(|[a, b]| ViewWindow::of_corners(a, b));
    let lines = doc.side_cache::<DraftingLines>();
    let mut guard = lock(&lines);
    let session = guard.get_or_insert_with(Session::default);
    session.line.set_shown(window);
}

/// Runs the `drafting_commands` query: every command with its id, name and
/// aliases, and the last one started (`last`, which Enter repeats), and
/// the command history of the session (`history`, mitcad#5228: its last
/// lines, oldest first).
pub(crate) fn commands<K: Kernel>(doc: &Document<K>) -> Value {
    let lines = doc.side_cache::<DraftingLines>();
    let mut guard = lock(&lines);
    let session = guard.get_or_insert_with(Session::default);
    let history: Vec<&str> = session.line.history().collect();
    json!({
        "commands": commands_json(session.line.registry()),
        "running": session.line.running(),
        "last": session.line.last_command(),
        "history": history,
    })
}

/// What the undo label calls a space of a drawing.
fn space_name(drawing: &mitcad_model_drawing::def::Drawing, sheet: Option<usize>) -> String {
    match sheet.and_then(|si| drawing.sheets.get(si)) {
        Some(s) => format!("the paper space of {} of {}", s.name, drawing.name),
        None => format!("the model space of {}", drawing.name),
    }
}

/// Ends the running command without a drawing (the design changed under
/// it, or its drawing is gone): what it did stays as the steps it made.
fn abandon(session: &mut Session) {
    if session.line.running().is_some() {
        let mut scratch = Drafting::new();
        session
            .line
            .input(&mut scratch, &SpaceId::Model, Input::Cancel);
        if session.line.running().is_some() {
            session
                .line
                .input(&mut scratch, &SpaceId::Model, Input::Cancel);
        }
    }
    session.drawing = None;
    session.sheet = None;
    session.viewport = None;
    session.depth = None;
    session.transparent = false;
}

/// The values of the design's number parameters by name (mitcad#4753).
fn parameter_values<K: Kernel>(
    doc: &Document<K>,
) -> std::collections::BTreeMap<String, mitcad_model::expr::Quantity> {
    doc.parameters()
        .table()
        .iter()
        .filter(|(_, p)| !p.is_text())
        .map(|(_, p)| (p.name().to_owned(), p.quantity()))
        .collect()
}

/// One input on a drawing, the running command's steps merged when it
/// ends. The response and the label of the undo step a command that ended
/// made. `viewport`: the model space viewport a command typed now runs
/// through (`sheet` then None).
fn feed<K: Kernel>(
    doc: &mut Document<K>,
    session: &mut Session,
    uid: DrawingUid,
    sheet: Option<usize>,
    viewport: Option<u32>,
    input: Input,
) -> Result<(Response, Option<String>), ApiError> {
    let old = doc.find_drawing(&uid.to_string())?;
    let space_label = space_name(old, sheet);
    let mut changed = old.clone();
    // The space a command starts in, made when the drawing has none yet.
    changed.space_mut(sheet).map_err(ApiError)?;
    let space = changed.space_id(sheet).map_err(ApiError)?;
    let label_of = |line: &CommandLine, command: &str| -> String {
        let name = line.registry().find(command).map_or(command, |d| d.name);
        format!("{name} in {space_label}")
    };
    let was_running = session.line.running().is_some();
    let transparent_before = session.transparent;
    // The layers the sheets' model space views freeze, which Purge keeps
    // (mitcad#4757).
    session
        .line
        .set_used_outside(super::drafting_purge::used_outside(&changed));
    // The layers frozen in the model space viewport the command runs in,
    // which a layer state saved there keeps (mitcad#5224).
    let on_viewport = session.line.running_viewport().or(viewport);
    session
        .line
        .set_viewport_frozen(super::drafting_layers::frozen_in_view(
            &changed,
            on_viewport,
        ));
    let symbol_places = if session.line.running() == Some("symbol") {
        super::symbols::places(doc, &changed, sheet)
    } else {
        Default::default()
    };
    let drafting = changed.drafting_for_commands().map_err(ApiError)?;
    let before = drafting.clone();
    // Typed coordinates are read in the current UCS of the place the
    // command runs in (mitcad#4902): a running one keeps its viewport.
    session.line.set_viewport(viewport);
    let place = UcsPlace::of(&space, session.line.running_viewport().or(viewport));
    session.line.set_ucs(drafting.ucs(&place));
    // The design's parameters, for dimensional constraints' expressions
    // (mitcad#4753).
    session.line.set_parameters(parameter_values(doc));
    // The design's undo stack, for U, Undo and Redo typed (mitcad#5228):
    // what they ask of it comes back as the response's `undo_request`.
    session
        .line
        .set_undo_state(doc.undo_depth(), doc.redo_label().is_some());
    // The symbol libraries for Add Symbol, with the views' scales once it
    // runs (mitcad#6225).
    if session.line.running() == Some("symbol") || !was_running {
        session
            .line
            .set_symbols(Some(super::symbols::source(doc, symbol_places)));
    }
    let response = session.line.input(drafting, &space, input);
    let mut drawn = *drafting != before;
    // A layer command's freeze in its model space viewport, and the
    // viewports' frozen layers forgetting a deleted layer (mitcad#5224).
    if let (Some(layers), Some(view)) = (&response.viewport_layers, on_viewport) {
        drawn |= super::drafting_layers::freeze_in_viewport(&mut changed, view, layers);
    }
    if drawn {
        super::drafting_layers::forget_in_views(&mut changed);
    }
    // The top-level command: the one a transparent one runs during.
    let top = response.outer.clone().or_else(|| response.command.clone());
    let label = match (&top, was_running) {
        (_, true) => session.label.clone(),
        (Some(id), false) => label_of(&session.line, id),
        // A command that ended where it started (noun-verb: Erase with a
        // selection, mitcad#5216): the one started last.
        (None, false) => session
            .line
            .last_command()
            .filter(|_| drawn)
            .map(|id| label_of(&session.line, id))
            .unwrap_or_default(),
    };
    if drawn {
        if session.depth.is_none() {
            session.depth = Some(doc.undo_depth());
        }
        if let Err(error) = doc.set_drawing(uid, label.clone(), changed) {
            // The drawing refused the change: the command ends, what it
            // did before staying as one step.
            if let Some(depth) = session.depth.take() {
                doc.merge_undo(depth, &label);
            }
            abandon(session);
            return Err(error.into());
        }
    }
    // The top-level command ended (not a transparent one during it): its
    // steps become one.
    let ended = response.before.is_some() || (response.ended.is_some() && !transparent_before);
    let mut undo = None;
    if ended
        && let Some(depth) = session.depth.take()
        && doc.undo_depth() > depth
    {
        doc.merge_undo(depth, &label);
        undo = Some(label);
    }
    session.transparent = response.outer.is_some();
    match top {
        Some(id) => {
            if !was_running || ended {
                session.label = label_of(&session.line, &id);
                session.drawing = Some(uid);
                session.sheet = sheet;
                session.viewport = viewport;
            }
        }
        None => {
            session.drawing = None;
            session.sheet = None;
            session.viewport = None;
        }
    }
    Ok((response, undo))
}

/// Runs `drafting_command_line`: the response of the command line
/// (`command`, `outer`, `prompt`, `message`, `ended`), with `drawing` and,
/// when a command ended having changed it, the label of its undo step
/// (`undo`).
fn run_input<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    sheet: Option<usize>,
    view: Option<u32>,
    input: Input,
) -> Result<Value, ApiError> {
    let uid = doc.find_drawing(text)?.uid;
    if let Some(si) = sheet
        && doc.find_drawing(text)?.sheets.len() <= si
    {
        return Err(ApiError(format!("{text} has no sheet {si}")));
    }
    // A model space viewport (mitcad#4902): its command runs in the model
    // space.
    let sheet = match view {
        Some(id) => {
            let Some(si) = sheet else {
                return Err(ApiError("a view is on a sheet: give its sheet".to_owned()));
            };
            let drawing = doc.find_drawing(text)?;
            let on_sheet = &drawing.sheets[si];
            if on_sheet.view(id).is_none() {
                return Err(ApiError(format!("there is no view {id} on the sheet")));
            }
            if on_sheet.subject(id).model_space().is_none() {
                return Err(ApiError(format!("view {id} is no model space viewport")));
            }
            None
        }
        None => sheet,
    };
    let lines = doc.side_cache::<DraftingLines>();
    let mut guard = lock(&lines);
    let session = guard.get_or_insert_with(Session::default);
    if session.line.running().is_some() {
        let gone = session
            .drawing
            .is_none_or(|on| doc.find_drawing(&on.to_string()).is_err());
        if gone || session.revision != Some(doc.revision()) {
            // The design changed under the running command (another
            // command, Undo) or its drawing is gone: it ends there.
            abandon(session);
        } else if let Some(on) = session.drawing
            && on != uid
        {
            // A command typed on another drawing ends the one running
            // first, as one starting on the same drawing does.
            let (on_sheet, on_viewport) = (session.sheet, session.viewport);
            feed(doc, session, on, on_sheet, on_viewport, Input::Cancel)?;
        }
    }
    // A running command goes on in its own space (and viewport).
    let (sheet, viewport) = match (session.line.running(), session.drawing) {
        (Some(_), Some(on)) if on == uid => (session.sheet, session.viewport),
        _ => (sheet, view),
    };
    keep_selection_on(session, uid, sheet);
    let (response, undo) = feed(doc, session, uid, sheet, viewport, input)?;
    session.revision = Some(doc.revision());
    let mut out = serde_json::to_value(&response).map_err(|e| ApiError(e.to_string()))?;
    // A named view restored (mitcad#5226): the sheet of its paper space.
    if let Some(ViewChange::Restore {
        paper: Some(key), ..
    }) = &response.view
        && let Some(si) = doc
            .find_drawing(&uid.to_string())?
            .sheets
            .iter()
            .position(|s| s.paper.as_deref() == Some(key.as_str()))
    {
        out["view"]["sheet"] = json!(si);
    }
    if let Some(plot) = response.plot {
        out["plot"] = plot_request(doc, uid, sheet, plot)?;
    }
    out["drawing"] = json!(uid.to_string());
    if let Some(undo) = undo {
        out["undo"] = json!(undo);
    }
    Ok(out)
}

/// What a plot that ended asks the app to print (mitcad#4756): its
/// `scope` and the `sheets` (from 0): the sheet its command ran on for
/// `current`, every sheet of the drawing for `all`. Empty when there is
/// none, which the app says.
fn plot_request<K: Kernel>(
    doc: &Document<K>,
    uid: DrawingUid,
    sheet: Option<usize>,
    plot: PlotRequest,
) -> Result<Value, ApiError> {
    let count = doc.find_drawing(&uid.to_string())?.sheets.len();
    let sheets: Vec<usize> = match (plot.scope, sheet) {
        (PlotScope::Current, Some(si)) if si < count => vec![si],
        (PlotScope::Current, _) => Vec::new(),
        (PlotScope::All, _) => (0..count).collect(),
    };
    let mut out = serde_json::to_value(plot).map_err(|e| ApiError(e.to_string()))?;
    out["sheets"] = json!(sheets);
    Ok(out)
}

/// What the snap query takes from the command line (mitcad#4738,
/// `drafting_snap.rs`).
pub(crate) struct LineSnap {
    /// The base point of the running command's step.
    pub(crate) base: Option<[f64; 2]>,
    /// The snap override typed for the next point.
    pub(crate) snap: Option<SnapOverride>,
    /// The temporary tracking points typed for the next point (`TT`).
    pub(crate) tracking: Vec<[f64; 2]>,
    /// The user coordinate system of the place (mitcad#4902).
    pub(crate) ucs: Ucs,
    /// The objects a click away from a snap point takes at a point step
    /// that takes an object too (its prompt's `types`, mitcad#5562);
    /// empty elsewhere.
    pub(crate) types: Vec<String>,
}

/// The current user coordinate system of this space of the drawing (of
/// the model space viewport the running command runs through, when it runs
/// there), and when the command line runs a command on this space with
/// nothing changed in the design since its last input: its step's base
/// point, the snap override and the temporary tracking points typed for
/// the next point, and the objects its point step takes too.
pub(crate) fn snap_state<K: Kernel>(
    doc: &Document<K>,
    drawing: &mitcad_model_drawing::def::Drawing,
    sheet: Option<usize>,
) -> LineSnap {
    let mut out = LineSnap {
        base: None,
        snap: None,
        tracking: Vec::new(),
        ucs: Ucs::WORLD,
        types: Vec::new(),
    };
    // The space's own UCS (mitcad#4902).
    let space = drawing.space_id(sheet).unwrap_or(SpaceId::Model);
    let ucs_of = |viewport: Option<u32>| {
        drawing
            .drafting
            .get()
            .map_or(Ucs::WORLD, |d| d.ucs(&UcsPlace::of(&space, viewport)))
    };
    out.ucs = ucs_of(None);
    let lines = doc.side_cache::<DraftingLines>();
    let guard = lock(&lines);
    let Some(session) = guard.as_ref() else {
        return out;
    };
    let on_space = session.line.running().is_some()
        && session.drawing == Some(drawing.uid)
        && session.sheet == sheet
        && session.revision == Some(doc.revision());
    if !on_space {
        return out;
    }
    // The running command's viewport's.
    out.ucs = ucs_of(session.line.running_viewport());
    let scratch;
    let drafting = match drawing.drafting.get() {
        Some(d) => d,
        None => {
            scratch = Drafting::new();
            &scratch
        }
    };
    if let Some(prompt) = session.line.state(drafting).prompt {
        out.base = prompt.base;
        out.snap = prompt.snap;
        out.tracking = prompt.tracking;
        if prompt.ask == Ask::Point {
            out.types = prompt.types;
        }
    }
    out
}

/// A change of the drawing's snap settings (`drafting_snap_settings`: F3,
/// F8, F10, F11 and their buttons, owner's decisions of 14.12.2026) while a
/// command runs: the command goes on, as after an input of its own.
/// `before` is the design's revision before the change; anything else
/// that changed the design since the command line's last input still ends
/// the command at its next input.
pub(crate) fn snap_settings_changed<K: Kernel>(doc: &Document<K>, before: u64) {
    let lines = doc.side_cache::<DraftingLines>();
    let mut guard = lock(&lines);
    if let Some(session) = guard.as_mut()
        && session.line.running().is_some()
        && session.revision == Some(before)
    {
        session.revision = Some(doc.revision());
    }
}

// The selection (mitcad#4739, `drafting_select.rs`): the command line's,
// of one space at a time.

/// Drops the selection when it was another space's: from now on it is
/// this one's.
fn keep_selection_on(session: &mut Session, uid: DrawingUid, sheet: Option<usize>) {
    if session.selected_on != Some((uid, sheet)) {
        *session.line.selection_mut() = Selection::default();
        session.selected_on = Some((uid, sheet));
        session.selection_revision = None;
    }
}

/// What the selection's command and query see of the command line.
pub(crate) struct SelectionLine<'a> {
    pub(crate) line: &'a mut CommandLine,
    /// A command runs on this space and asks for a selection now: clicks
    /// and windows add to the selection whatever the click rule.
    pub(crate) selecting: bool,
}

/// Runs `f` on the command line with the selection of a drawing's space:
/// the selection is dropped first when it was another space's, and once
/// after each change of the design what is gone or can no longer be
/// selected leaves it (the selection is walked, not the space).
pub(crate) fn with_selection<K: Kernel, T>(
    doc: &Document<K>,
    drawing: &mitcad_model_drawing::def::Drawing,
    sheet: Option<usize>,
    f: impl FnOnce(SelectionLine<'_>, &Drafting, &SpaceId) -> T,
) -> Result<T, ApiError> {
    let space = drawing.space_id(sheet).map_err(ApiError)?;
    let lines = doc.side_cache::<DraftingLines>();
    let mut guard = lock(&lines);
    let session = guard.get_or_insert_with(Session::default);
    keep_selection_on(session, drawing.uid, sheet);
    let scratch;
    let drafting = match drawing.drafting.get() {
        Some(d) => d,
        None => {
            scratch = Drafting::new();
            &scratch
        }
    };
    let revision = doc.revision();
    if session.selection_revision != Some(revision) {
        session.line.selection_mut().retain_in(drafting, &space);
        session.selection_revision = Some(revision);
    }
    let selecting = session.line.running().is_some()
        && session.drawing == Some(drawing.uid)
        && session.sheet == sheet
        && session.revision == Some(revision)
        && session
            .line
            .state(drafting)
            .prompt
            .is_some_and(|p| p.ask == Ask::Selection);
    let line = SelectionLine {
        line: &mut session.line,
        selecting,
    };
    Ok(f(line, drafting, &space))
}

// Live previews (mitcad#5542, `drafting_preview.rs`).

/// Runs `f` on the command line and the drawing's drafting (an empty one
/// while the drawing has none yet) when the command line runs a command
/// on this space of the drawing (`sheet`: None for the model space, also
/// through a model space viewport) with nothing changed in the design
/// since its last input; None otherwise.
pub(crate) fn with_running<K: Kernel, T>(
    doc: &Document<K>,
    drawing: &mitcad_model_drawing::def::Drawing,
    sheet: Option<usize>,
    f: impl FnOnce(&CommandLine, &Drafting) -> T,
) -> Option<T> {
    let lines = doc.side_cache::<DraftingLines>();
    let guard = lock(&lines);
    let session = guard.as_ref()?;
    let on_space = session.line.running().is_some()
        && session.drawing == Some(drawing.uid)
        && session.sheet == sheet
        && session.revision == Some(doc.revision());
    if !on_space {
        return None;
    }
    // A drawing without a 2D drafting yet (its first command): an empty
    // one, as the command line reads it (mitcad#5592).
    let scratch;
    let drafting = match drawing.drafting.get() {
        Some(d) => d,
        None => {
            scratch = Drafting::new();
            &scratch
        }
    };
    Some(f(&session.line, drafting))
}
