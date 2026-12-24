// SPDX-License-Identifier: MIT
//! The command line's state (mitcad#4735): the running command, the
//! values it has taken, the drawing as it was when it started, a
//! transparent command running during it, the last command, the last
//! point, the user coordinate system and a snap typed for the next point.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use mitcad_expr::Quantity;
use mitcad_geom2d::geometry::P2;

use super::input::{Typing, Ucs, match_option, read_typed_in, show_number};
use super::registry::{CommandDef, Registry};
use super::snap::{PointModifier, SnapOverride};
use super::{
    Ask, Command, CommandOption, Context, PlotRequest, RecoverRequest, Request, Step, UndoRequest,
    UndoState, Value, ViewChange, ViewportLayers,
};
use crate::clipboard::Clip;
use crate::handle::Handle;
use crate::inquiry::Report;
use crate::space::{Drafting, SpaceId};
use crate::symbols::SymbolSource;
use crate::units::DrawingUnits;
use crate::xref::XrefFiles;

// The selection (mitcad#4739): noun-verb, verb-noun, ALL, P, W and C.
mod selecting;
use crate::select::{Selection, WindowKind};

// The command history (mitcad#5228): the prompts and answers as text.
mod history;
use history::History;

// Live previews of the running command's next step (mitcad#5542).
mod preview;
pub use preview::Preview;

/// What the user gives the command line.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "input", rename_all = "snake_case")]
pub enum Input {
    /// Typed text and Enter (or Space where no text is asked): a command's
    /// id, name or alias when none runs (empty text repeats the last
    /// command), otherwise a value or an option for the running command
    /// (empty text is Enter), `U` to take back its last value, a
    /// transparent command (`'zoom`), a snap override (`END`) or a point
    /// modifier (`FROM`, `M2P`) at a point prompt. `cursor`: where the
    /// pointer is in the drawing, the direction of a direct distance.
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<P2>,
    },
    /// A point clicked in the view, snapped already.
    Point { at: P2 },
    /// The entities selected in the view.
    Selection { handles: Vec<Handle> },
    /// An option clicked in the prompt, by its id.
    Option { id: String },
    /// An entity picked in the view at a point (mitcad#4742), for a step
    /// that asks for one entity ([`Ask::Entity`]); at a point step its
    /// point (the entity, at a point step that takes an object too: its
    /// prompt's `types`, mitcad#5562), at a selection step the entity
    /// alone.
    Pick { handle: Handle, at: P2 },
    /// Enter with nothing typed: the request's default, or the command's
    /// end where it ends; the last command again when none runs.
    Enter,
    /// Esc: ends the running command, keeping what it has done (a
    /// transparent one: the command it ran in goes on).
    Cancel,
    /// Takes back the last value the running command took (`U`, or
    /// Backspace in an empty field).
    Back,
    /// Starts the last command again.
    Repeat,
}

/// The request of the running command as the command line shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PromptView {
    pub ask: Ask,
    pub prompt: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<CommandOption>,
    /// The default as typed (`10,5`, `12.5`, `45°`, an option's name).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<P2>,
    /// The snap typed for the next point (`END`), which the view snaps
    /// that point to alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snap: Option<SnapOverride>,
    /// The temporary tracking points typed for the next point (`TT`, then
    /// a point each, mitcad#4738): the view tracks from them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracking: Vec<P2>,
    /// How many entities are selected (mitcad#4739): at a selection
    /// prompt Enter gives them.
    #[serde(default, skip_serializing_if = "selecting::is_zero")]
    pub selected: usize,
    /// The point the step marks in the drawing area (mitcad#5221: Edit
    /// Polyline's current vertex), painted in the hover color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<P2>,
    /// The text asked is a multiline text's with its formatting codes
    /// (mitcad#5222): the in-place editor shows it formatted.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rich: bool,
    /// The entities an entity step takes, by their DXF type names
    /// (mitcad#5351, [`Request::types`]); empty: any. The view's pick
    /// asks `drafting_pick` for the nearest of these. At a point step
    /// (mitcad#5562): the objects a click away from a snap point takes
    /// (`drafting_snap`'s `object`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
}

/// How a command ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ending {
    /// It finished: what it did stays.
    Finished,
    /// It was ended with Esc (or by starting another command): what it
    /// had done stays.
    Cancelled,
}

/// What the command line answers an input with.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Response {
    /// The running command's id; None when none runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The command a transparent one runs during, which goes on after it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outer: Option<String>,
    /// Its current request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<PromptView>,
    /// Why the input was refused, in words; the request stays.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// How the command ended with this input, if it did (a command started
    /// while another ran ends that one first).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ended: Option<Ending>,
    /// The drawing as it was before the command that ended with this
    /// input, when that command changed it: the model's one undo step (a
    /// transparent command's changes are part of the command it ran in).
    #[serde(skip)]
    pub before: Option<Drafting>,
    /// What a view command that ended with this input asks the view to
    /// do (mitcad#4737): zoom or pan; it changes no drawing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub view: Option<ViewChange>,
    /// What a measure or an inquiry that took this input reports
    /// (mitcad#4750): its rows in the drawing's formats.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<Report>,
    /// What a copy command that ended with this input put on the
    /// clipboard (mitcad#4750), for the app's system clipboard.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clipboard: Option<Clip>,
    /// What a plot that ended with this input asks the app to print
    /// (mitcad#4756): the sheets for the system's printer, which the
    /// model has none of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plot: Option<PlotRequest>,
    /// What a U, Undo or Redo that ended with this input asks the app's
    /// undo stack to do (mitcad#5228): `undo` with its `steps`, or
    /// `redo`; the model's command line has no undo stack of its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub undo_request: Option<UndoRequest>,
    /// The lines this input added to the command history (mitcad#5228):
    /// the prompt with its answer, then what the command line said.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<String>,
    /// The layers a layer command that ended with this input freezes and
    /// thaws in the model space viewport it ran in (mitcad#5224): the
    /// viewport is the caller's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub viewport_layers: Option<ViewportLayers>,
    /// What a Recover that ended with this input asks the app to open
    /// (mitcad#5229): the damaged drawing file, read as far as it can be
    /// into a new design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recover: Option<RecoverRequest>,
    /// The drawing file an Open Reference that ended with this input asks
    /// the app to open in its own tab (mitcad#5215), absolute.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
}

/// A value a running command took, or a transparent command run during
/// it with its values (given again when the command starts again).
#[derive(Clone, Debug)]
enum Taken {
    Value(Value),
    Transparent { def: CommandDef, values: Vec<Value> },
}

/// A command running.
struct Running {
    def: CommandDef,
    command: Box<dyn Command>,
    space: SpaceId,
    /// The model space viewport it runs in (mitcad#4902).
    viewport: Option<u32>,
    /// The drawing when the command started.
    start: Drafting,
    /// The last point when the command started.
    start_point: Option<P2>,
    /// What it took, in order.
    taken: Vec<Taken>,
    /// The selection when it started, which Quick Select can apply to
    /// (mitcad#5216); given again when it starts again.
    selection_at_start: Vec<Handle>,
    /// The selection given to a command whose first step asks for
    /// something else (mitcad#5223), given again as it starts again.
    selection: Vec<Handle>,
}

impl Running {
    /// The values it took, without the transparent commands'.
    fn values(&self) -> Vec<Value> {
        self.taken
            .iter()
            .filter_map(|t| match t {
                Taken::Value(v) => Some(v.clone()),
                Taken::Transparent { .. } => None,
            })
            .collect()
    }
}

/// What a command is given as it starts again ([`Running::fresh`]).
struct Givens {
    clipboard: Option<Arc<Clip>>,
    files: Option<Arc<XrefFiles>>,
    undo_state: UndoState,
    shown: Option<crate::named_views::ViewWindow>,
    symbols: Option<Arc<SymbolSource>>,
}

impl Running {
    /// A new run of its command, given what it was given as it started.
    fn fresh(&self, givens: Givens) -> Box<dyn Command> {
        let mut command = (self.def.make)();
        command.given_clipboard(givens.clipboard);
        command.given_files(givens.files);
        command.given_undo(givens.undo_state);
        command.given_selection(&self.selection_at_start);
        command.given_objects(&self.selection);
        command.given_shown(givens.shown);
        command.given_symbols(givens.symbols);
        command
    }
}

/// Gives a command started again the values of `taken` on the drawing of
/// `cx`, the transparent commands' runs too, the constraints kept as when
/// each was given (mitcad#4753): the last point given since `last_point`;
/// Err when a value it took before ends or refuses it now (the command
/// does not follow from its values alone).
fn feed(
    command: &mut dyn Command,
    cx: &mut Context<'_>,
    taken: &[Taken],
    mut last_point: Option<P2>,
) -> Result<Option<P2>, ()> {
    for entry in taken {
        match entry {
            Taken::Value(value) => {
                let unkept = (!cx.drafting.constraints.is_empty()).then(|| cx.drafting.clone());
                match command.take(value.clone(), cx) {
                    Ok(Step::Next) => {
                        if let Some(b) = &unkept {
                            crate::constraint::keep(b, cx.drafting);
                        }
                    }
                    Ok(Step::Done) | Err(_) => return Err(()),
                }
                if let Value::Point(p) = value {
                    last_point = Some(*p);
                }
            }
            Taken::Transparent { def, values } => {
                let mut transparent = (def.make)();
                for (i, value) in values.iter().enumerate() {
                    let unkept = (!cx.drafting.constraints.is_empty()).then(|| cx.drafting.clone());
                    match transparent.take(value.clone(), cx) {
                        Ok(Step::Next) => {}
                        Ok(Step::Done) if i + 1 == values.len() => {}
                        _ => return Err(()),
                    }
                    if let Some(b) = &unkept {
                        crate::constraint::keep(b, cx.drafting);
                    }
                    if let Value::Point(p) = value {
                        last_point = Some(*p);
                    }
                }
            }
        }
    }
    Ok(last_point)
}

/// A point modifier being given its points.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Modifier {
    /// `FROM`: its base point once given.
    From(Option<P2>),
    /// `M2P`: its first point once given.
    MidBetween(Option<P2>),
    /// `W` or `C` at a selection prompt (mitcad#4739): its first corner
    /// once given.
    Window(WindowKind, Option<P2>),
}

/// The command line: at most one command running at a time (and a
/// transparent one during it), on one drawing. It keeps no drawing of its
/// own but the one its command started on; the caller hands it the
/// drawing with every input.
pub struct CommandLine {
    registry: Registry,
    running: Option<Running>,
    /// The command a transparent one runs during.
    outer: Option<Running>,
    last_command: Option<&'static str>,
    last_point: Option<P2>,
    ucs: Ucs,
    /// The model space viewport a command typed now starts in
    /// (mitcad#4902); None elsewhere.
    viewport: Option<u32>,
    /// A snap typed for the next point.
    snap: Option<SnapOverride>,
    /// Temporary tracking points given for the next point (`TT`).
    tracking: Vec<P2>,
    /// A point modifier being given its points.
    modifier: Option<Modifier>,
    /// What a view command that ended asks the view to do, until the
    /// response to the input takes it.
    view: Option<ViewChange>,
    /// The selected entities (mitcad#4739).
    selection: Selection,
    /// What the command that took the last value reports, until the
    /// response to the input takes it (mitcad#4750).
    report: Option<Report>,
    /// What a copy command that ended put on the clipboard, until the
    /// response to the input takes it.
    copied: Option<Clip>,
    /// The clipboard paste commands paste (mitcad#4750): the last copy's,
    /// or what the caller set.
    clipboard: Option<Arc<Clip>>,
    /// The design's parameters, which dimensional constraints' expressions
    /// use (mitcad#4753); what the caller set.
    parameters: Arc<BTreeMap<String, Quantity>>,
    /// Where the external reference commands read drawing files
    /// (mitcad#4755); None where the caller lets it read none.
    files: Option<Arc<XrefFiles>>,
    /// What a plot that ended asks the app to print (mitcad#4756), until
    /// the response to the input takes it.
    plot: Option<PlotRequest>,
    /// What a Recover that ended asks the app to open (mitcad#5229), until
    /// the response to the input takes it.
    recover: Option<RecoverRequest>,
    /// What an Open Reference that ended asks the app to open
    /// (mitcad#5215), until the response to the input takes it.
    open: Option<String>,
    /// The table entries the drawing uses outside its drafting data
    /// (mitcad#4757: the layers its sheets' model space views freeze),
    /// which Purge keeps; what the caller set.
    used_outside: Arc<BTreeSet<Handle>>,
    /// The undo stack as the caller last told it (mitcad#5228); its
    /// mark is the last of `marks`.
    undo_state: UndoState,
    /// The undo depths Undo's Mark set, kept for the session; those
    /// deeper than the stack is now are gone.
    marks: Vec<usize>,
    /// What a U, Undo or Redo that ended asks the app to do, until the
    /// response to the input takes it.
    undo_request: Option<UndoRequest>,
    /// The command history (mitcad#5228).
    history: History,
    /// What a layer command that ended freezes and thaws in its model
    /// space viewport (mitcad#5224), until the response to the input
    /// takes it.
    viewport_layers: Option<ViewportLayers>,
    /// The layers frozen in the model space viewport commands run in
    /// (mitcad#5224); what the caller set.
    viewport_frozen: Arc<Vec<Handle>>,
    /// What the view shows of the space the caller works in (mitcad#5226:
    /// View's Save); what the caller set.
    shown: Option<crate::named_views::ViewWindow>,
    /// The symbol libraries Add Symbol places from (mitcad#6225); what the
    /// caller set.
    symbols: Option<Arc<SymbolSource>>,
}

impl Default for CommandLine {
    fn default() -> Self {
        Self::new(Registry::standard())
    }
}

impl CommandLine {
    pub fn new(registry: Registry) -> CommandLine {
        CommandLine {
            registry,
            running: None,
            outer: None,
            last_command: None,
            last_point: None,
            ucs: Ucs::WORLD,
            viewport: None,
            snap: None,
            tracking: Vec::new(),
            modifier: None,
            view: None,
            selection: Selection::default(),
            report: None,
            copied: None,
            clipboard: None,
            parameters: Arc::default(),
            files: None,
            plot: None,
            recover: None,
            open: None,
            used_outside: Arc::default(),
            undo_state: UndoState::default(),
            marks: Vec::new(),
            undo_request: None,
            history: History::default(),
            viewport_layers: None,
            viewport_frozen: Arc::default(),
            shown: None,
            symbols: None,
        }
    }

    /// Tells the command line the design's undo stack (mitcad#5228): how
    /// many steps Undo can take back and whether Redo has one, before an
    /// input. Undo's marks deeper than `depth` go.
    pub fn set_undo_state(&mut self, depth: usize, redo: bool) {
        self.marks.retain(|m| *m <= depth);
        self.undo_state = UndoState {
            depth,
            redo,
            mark: self.marks.last().copied(),
        };
    }

    /// Sets the layers frozen in the model space viewport commands run
    /// in (mitcad#5224: a layer state saved there keeps them as its VP
    /// Freeze).
    pub fn set_viewport_frozen(&mut self, frozen: Vec<Handle>) {
        self.viewport_frozen = Arc::new(frozen);
    }

    /// Sets what the view shows of the space the caller works in, in its
    /// coordinates (mitcad#5226: what View's Save saves); None when the
    /// caller does not say. A command running gets it when it is given a
    /// value.
    pub fn set_shown(&mut self, shown: Option<crate::named_views::ViewWindow>) {
        self.shown = shown;
    }

    /// Sets the symbol libraries and the sheets' views Add Symbol works
    /// with (mitcad#6225). A command running gets them when it is given a
    /// value.
    pub fn set_symbols(&mut self, symbols: Option<SymbolSource>) {
        self.symbols = symbols.map(Arc::new);
    }

    /// Lets the external reference commands read drawing files, relative
    /// paths against the design's folder (mitcad#4755); None lets them
    /// read none. A command running gets them when it is given a value.
    pub fn set_files(&mut self, files: Option<XrefFiles>) {
        if self.files.as_deref() != files.as_ref() {
            self.files = files.map(Arc::new);
        }
    }

    /// Sets the table entries the drawing uses outside its drafting data
    /// (mitcad#4757), which Purge keeps.
    pub fn set_used_outside(&mut self, used: BTreeSet<Handle>) {
        self.used_outside = Arc::new(used);
    }

    /// Sets the design's parameters the dimensional constraints'
    /// expressions use (mitcad#4753): their values by name, lengths in
    /// millimeters.
    pub fn set_parameters(&mut self, parameters: BTreeMap<String, Quantity>) {
        self.parameters = Arc::new(parameters);
    }

    /// The design's parameters as last set.
    pub fn parameters(&self) -> &BTreeMap<String, Quantity> {
        &self.parameters
    }

    /// The clipboard paste commands paste (mitcad#4750).
    pub fn clipboard(&self) -> Option<&Arc<Clip>> {
        self.clipboard.as_ref()
    }

    /// Sets the clipboard (the system clipboard's drafting entities, from
    /// another design); None empties it. A paste command running goes on
    /// with what it started with.
    pub fn set_clipboard(&mut self, clip: Option<Arc<Clip>>) {
        self.clipboard = clip;
    }

    pub fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The registry to change (the user's alias file).
    pub fn registry_mut(&mut self) -> &mut Registry {
        &mut self.registry
    }

    /// The running command's id (a transparent one's while it runs).
    pub fn running(&self) -> Option<&'static str> {
        self.running.as_ref().map(|r| r.def.id)
    }

    /// The last command started (not a transparent one run during
    /// another).
    pub fn last_command(&self) -> Option<&'static str> {
        self.last_command
    }

    /// The last point given, which relative coordinates start from.
    pub fn last_point(&self) -> Option<P2> {
        self.last_point
    }

    /// The user coordinate system typed coordinates are read in.
    pub fn ucs(&self) -> Ucs {
        self.ucs
    }

    /// Sets the user coordinate system typed coordinates are read in:
    /// the current one of the place the command runs in (mitcad#4902,
    /// [`crate::Drafting::ucs`]), which the caller sets before each input.
    pub fn set_ucs(&mut self, ucs: Ucs) {
        self.ucs = ucs;
    }

    /// The model space viewport a command typed now starts in
    /// (mitcad#4902).
    pub fn viewport(&self) -> Option<u32> {
        self.viewport
    }

    /// Sets the model space viewport a command typed now starts in (its
    /// space then the model space); a running command keeps its own.
    pub fn set_viewport(&mut self, viewport: Option<u32>) {
        self.viewport = viewport;
    }

    /// The model space viewport the running command runs in.
    pub fn running_viewport(&self) -> Option<u32> {
        self.running.as_ref().and_then(|r| r.viewport)
    }

    /// What the command line shows now, without an input.
    pub fn state(&self, drafting: &Drafting) -> Response {
        self.respond(drafting, None, None, None)
    }

    /// Starts a command by its id, name or alias in a space of the
    /// drawing, ending a running one first (what it did stays: its undo
    /// step is the response's `before`).
    pub fn start(&mut self, typed: &str, drafting: &mut Drafting, space: &SpaceId) -> Response {
        let asked = format!("Command: {}", typed.trim());
        let response = self.start_command(typed, drafting, space);
        let response = self.with_view(response);
        self.recorded(asked, response)
    }

    /// The response with the view change of a view command that ended.
    fn with_view(&mut self, mut response: Response) -> Response {
        response.view = self.view.take();
        response.report = self.report.take();
        response.clipboard = self.copied.take();
        response.plot = self.plot.take();
        response.undo_request = self.undo_request.take();
        response.viewport_layers = self.viewport_layers.take();
        response.recover = self.recover.take();
        response.open = self.open.take();
        response
    }

    fn start_command(&mut self, typed: &str, drafting: &mut Drafting, space: &SpaceId) -> Response {
        let (ended, before) = self.end_all(drafting);
        let found = self.registry.find(typed.trim_start_matches('\'')).copied();
        // A variable's name typed alone (mitcad#5228): Variable on it.
        let variable = found.is_none() && crate::variables::known(drafting, typed);
        let setvar = || self.registry.find("setvar").copied().filter(|_| variable);
        let Some(def) = found.or_else(setvar) else {
            let message = if typed.trim().is_empty() {
                "Type a command.".to_string()
            } else {
                format!("“{}” is no drafting command.", typed.trim())
            };
            return self.respond(drafting, Some(message), ended, before);
        };
        if drafting.space(space).is_none() {
            return self.respond(
                drafting,
                Some("The drawing has no such space.".to_string()),
                ended,
                before,
            );
        }
        self.last_command = Some(def.id);
        self.running = Some(self.new_run(def, space.clone(), drafting));
        // A value given at once (mitcad#5228): the variable typed, or what
        // a command that asks nothing takes. A command ended by this start
        // and the new one are one undo step when both changed the drawing.
        let first = if variable {
            Some(Value::Text(typed.trim().to_string()))
        } else {
            self.running.as_ref().and_then(|r| {
                r.command
                    .at_start()
                    .or_else(|| r.command.at_once().then_some(Value::Enter))
            })
        };
        if let Some(value) = first {
            let response = self.give(drafting, value);
            return Response {
                ended: response.ended.or(ended),
                before: before.or(response.before),
                ..response
            };
        }
        // Noun-verb (mitcad#4739): the selection given at once. A
        // command ended by this start and the new one are one undo step
        // when both changed the drawing.
        if let Some(response) = self.give_selection_at_start(drafting) {
            return Response {
                ended: response.ended.or(ended),
                before: before.or(response.before),
                ..response
            };
        }
        self.respond(drafting, None, ended, before)
    }

    fn new_run(&self, def: CommandDef, space: SpaceId, drafting: &Drafting) -> Running {
        let mut command = (def.make)();
        command.given_clipboard(self.clipboard.clone());
        command.given_files(self.files.clone());
        command.given_undo(self.undo_state);
        let selection_at_start = self.selection.handles().to_vec();
        command.given_selection(&selection_at_start);
        command.given_shown(self.shown);
        command.given_symbols(self.symbols.clone());
        // A viewport shows the model space: in a paper space there is none.
        let viewport = match space {
            SpaceId::Model => self.viewport,
            SpaceId::Paper(_) => None,
        };
        Running {
            def,
            command,
            space,
            viewport,
            start: drafting.clone(),
            start_point: self.last_point,
            taken: Vec::new(),
            selection_at_start,
            selection: Vec::new(),
        }
    }

    /// Handles one input. `space` is where a command typed now starts.
    pub fn input(&mut self, drafting: &mut Drafting, space: &SpaceId, input: Input) -> Response {
        let asked = self.asked(drafting, &input);
        let response = self.take_input(drafting, space, input);
        let response = self.with_view(response);
        self.recorded(asked, response)
    }

    fn take_input(&mut self, drafting: &mut Drafting, space: &SpaceId, input: Input) -> Response {
        if self.running.is_none() {
            return match input {
                Input::Text { text, .. } if !text.trim().is_empty() => {
                    self.start_command(&text, drafting, space)
                }
                // Enter or Space at an empty prompt: the last command again.
                Input::Text { .. } | Input::Enter | Input::Repeat => match self.last_command {
                    Some(id) => self.start_command(id, drafting, space),
                    None => self.respond(drafting, None, None, None),
                },
                // Esc with nothing running clears the selection
                // (mitcad#4739).
                Input::Cancel => {
                    self.selection.clear();
                    self.respond(drafting, None, None, None)
                }
                // Nothing runs: nothing to take, cancel or take back.
                _ => self.respond(drafting, None, None, None),
            };
        }
        match input {
            Input::Cancel => {
                let (ended, before) = self.end_one(drafting);
                self.respond(drafting, None, ended, before)
            }
            Input::Repeat => {
                let id = self
                    .outer
                    .as_ref()
                    .or(self.running.as_ref())
                    .map(|r| r.def.id);
                self.start_command(id.unwrap_or_default(), drafting, space)
            }
            Input::Back => self.back(drafting),
            Input::Text { text, cursor } => match self.typed_control(&text, drafting) {
                Some(response) => response,
                None => self.value_input(drafting, Input::Text { text, cursor }),
            },
            other => self.value_input(drafting, other),
        }
    }

    /// What typed text does besides giving a value: `U` takes back the
    /// last value, a transparent command starts, a snap override or a
    /// point modifier is taken for the next point. None when it is a
    /// value (or an option) for the request. Nothing of this where the
    /// request asks for a text.
    fn typed_control(&mut self, text: &str, drafting: &mut Drafting) -> Option<Response> {
        let typed = text.trim();
        let request = self.effective_request(drafting)?;
        if typed.is_empty() || request.ask == Ask::Text {
            return None;
        }
        // An option of the step's own comes first (an ambiguous beginning
        // of one is refused as a value).
        if !matches!(match_option(typed, &request.options), Ok(None)) {
            return None;
        }
        let lower = typed.to_lowercase();
        if lower == "u" || lower == "undo" {
            return Some(self.back(drafting));
        }
        // ALL, P, W and C at a selection prompt (mitcad#4739), before the
        // transparent commands (`p` is Pan's alias).
        if request.ask == Ask::Selection
            && let Some(response) = self.typed_selection(typed, drafting)
        {
            return Some(response);
        }
        let quoted = typed.strip_prefix('\'');
        let def = self.registry.find(quoted.unwrap_or(typed)).copied();
        match def {
            Some(def) if def.transparent => {
                // Quick Select and Select Similar give a selection
                // (mitcad#5216): only where one is asked for.
                if super::select_cmds::runs_at_selection_only(def.id)
                    && request.ask != Ask::Selection
                {
                    let message = format!(
                        "{} runs at a selection prompt or with no command running.",
                        def.name
                    );
                    return Some(self.respond(drafting, Some(message), None, None));
                }
                if self.outer.is_some() {
                    let message = format!(
                        "{} cannot run during another transparent command.",
                        def.name
                    );
                    return Some(self.respond(drafting, Some(message), None, None));
                }
                return Some(self.start_transparent(def, drafting));
            }
            Some(def) if quoted.is_some() => {
                let message = format!("{} cannot run during another command.", def.name);
                return Some(self.respond(drafting, Some(message), None, None));
            }
            _ => {}
        }
        if request.ask == Ask::Point {
            if let Some(snap) = SnapOverride::typed(typed) {
                self.snap = Some(snap);
                return Some(self.respond(drafting, None, None, None));
            }
            if self.modifier.is_none()
                && let Some(modifier) = PointModifier::typed(typed)
            {
                self.modifier = Some(match modifier {
                    PointModifier::From => Modifier::From(None),
                    PointModifier::MidBetween => Modifier::MidBetween(None),
                });
                self.snap = None;
                return Some(self.respond(drafting, None, None, None));
            }
        }
        None
    }

    /// Starts a transparent command during the running one, which waits.
    fn start_transparent(&mut self, def: CommandDef, drafting: &mut Drafting) -> Response {
        let Some(outer) = self.running.take() else {
            return self.respond(drafting, None, None, None);
        };
        let mut run = self.new_run(def, outer.space.clone(), drafting);
        run.viewport = outer.viewport;
        self.outer = Some(outer);
        self.running = Some(run);
        self.snap = None;
        self.tracking.clear();
        self.modifier = None;
        self.respond(drafting, None, None, None)
    }

    /// The running command's request.
    fn request(&self, drafting: &Drafting) -> Option<Request> {
        let run = self.running.as_ref()?;
        Some(run.command.request(drafting, &run.space))
    }

    /// The request as the command line asks it: a point modifier's own
    /// while it takes its points, else the command's.
    fn effective_request(&self, drafting: &Drafting) -> Option<Request> {
        let request = self.request(drafting)?;
        Some(match self.modifier {
            None => request,
            Some(Modifier::From(None)) => Request::new(Ask::Point, "Base point of the offset"),
            Some(Modifier::From(Some(base))) => {
                Request::new(Ask::Point, "Offset from the base point").base(Some(base))
            }
            Some(Modifier::MidBetween(None)) => {
                Request::new(Ask::Point, "First point of the middle")
            }
            Some(Modifier::MidBetween(Some(first))) => {
                Request::new(Ask::Point, "Second point of the middle").base(Some(first))
            }
            Some(Modifier::Window(kind, None)) => Request::new(
                Ask::Point,
                match kind {
                    WindowKind::Window => "First corner of the window",
                    WindowKind::Crossing => "First corner of the crossing",
                },
            ),
            Some(Modifier::Window(_, Some(first))) => {
                Request::new(Ask::Point, "Opposite corner").base(Some(first))
            }
        })
    }

    /// An input giving the request a value; a point modifier's points
    /// worked out first.
    fn value_input(&mut self, drafting: &mut Drafting, input: Input) -> Response {
        let Some(request) = self.effective_request(drafting) else {
            return self.respond(drafting, None, None, None);
        };
        let units = *drafting.units();
        // A `FROM` offset's relative coordinates start at its base point.
        let last_point = match self.modifier {
            Some(Modifier::From(Some(base))) => Some(base),
            _ => self.last_point,
        };
        let value = match self.value_of(input, &request, &units, last_point) {
            Ok(value) => value,
            Err(message) => return self.respond(drafting, Some(message), None, None),
        };
        // A temporary tracking point (`TT`, mitcad#4738): the view tracks
        // from it; the request stays.
        if self.snap == Some(SnapOverride::Tracking)
            && let Value::Point(p) = value
        {
            self.snap = None;
            self.tracking.push(p);
            return self.respond(drafting, None, None, None);
        }
        let Some(modifier) = self.modifier else {
            return self.give(drafting, value);
        };
        let Value::Point(p) = value else {
            let message = "Give a point: a point modifier takes points only.".to_string();
            return self.respond(drafting, Some(message), None, None);
        };
        self.snap = None;
        match modifier {
            Modifier::From(None) => {
                self.modifier = Some(Modifier::From(Some(p)));
                self.respond(drafting, None, None, None)
            }
            Modifier::MidBetween(None) => {
                self.modifier = Some(Modifier::MidBetween(Some(p)));
                self.respond(drafting, None, None, None)
            }
            Modifier::From(Some(_)) => {
                self.modifier = None;
                self.give(drafting, Value::Point(p))
            }
            Modifier::MidBetween(Some(first)) => {
                self.modifier = None;
                let middle = [(first[0] + p[0]) / 2.0, (first[1] + p[1]) / 2.0];
                self.give(drafting, Value::Point(middle))
            }
            Modifier::Window(kind, None) => {
                self.modifier = Some(Modifier::Window(kind, Some(p)));
                self.respond(drafting, None, None, None)
            }
            Modifier::Window(kind, Some(first)) => {
                self.modifier = None;
                self.window_selected(drafting, kind, first, p)
            }
        }
    }

    /// The value an input gives the request.
    fn value_of(
        &self,
        input: Input,
        request: &Request,
        units: &DrawingUnits,
        last_point: Option<P2>,
    ) -> Result<Value, String> {
        // At a selection prompt Enter gives the selection (mitcad#4739),
        // before what the step takes for Enter.
        let enter = || -> Result<Value, String> {
            Ok(self
                .enter_value(request.ask)
                .or_else(|| request.default.clone())
                .unwrap_or(Value::Enter))
        };
        match input {
            Input::Text { text, cursor } => {
                if text.trim().is_empty() {
                    enter()
                } else {
                    let typing = Typing {
                        units,
                        ucs: self.ucs,
                        last_point,
                        cursor,
                    };
                    // A step that reads some texts its own way (mitcad#6225),
                    // not while a point modifier takes its points.
                    let own = self
                        .running
                        .as_ref()
                        .filter(|_| self.modifier.is_none())
                        .and_then(|r| r.command.typed_as(&text));
                    read_typed_in(&text, own.as_ref().unwrap_or(request), &typing)
                }
            }
            Input::Enter => enter(),
            Input::Point { at } => match (request.ask, request.base) {
                (Ask::Point | Ask::Entity, _) => Ok(Value::Point(at)),
                (Ask::Distance, Some(base)) => {
                    Ok(Value::Distance((at[0] - base[0]).hypot(at[1] - base[1])))
                }
                (Ask::Angle, Some(base)) if at != base => {
                    Ok(Value::Angle((at[1] - base[1]).atan2(at[0] - base[0])))
                }
                _ => Err(not_a_click(request.ask)),
            },
            Input::Selection { handles } => {
                if request.ask == Ask::Selection {
                    Ok(Value::Selection(handles))
                } else {
                    Err("This step takes no selection.".to_string())
                }
            }
            Input::Pick { handle, at } => match request.ask {
                Ask::Entity => Ok(Value::Pick { handle, at }),
                // A point step that takes an object too (mitcad#5562).
                Ask::Point if !request.types.is_empty() => Ok(Value::Pick { handle, at }),
                Ask::Point => Ok(Value::Point(at)),
                Ask::Selection => Ok(Value::Selection(vec![handle])),
                _ => Err(not_a_click(request.ask)),
            },
            Input::Option { id } => {
                if request.options.iter().any(|o| o.id == id) {
                    Ok(Value::Option(id))
                } else {
                    Err("This step has no such option.".to_string())
                }
            }
            Input::Cancel | Input::Back | Input::Repeat => Err("No command runs.".to_string()),
        }
    }

    /// Gives the running command a value.
    fn give(&mut self, drafting: &mut Drafting, value: Value) -> Response {
        let parameters = Arc::clone(&self.parameters);
        let files = self.files.clone();
        let shown = self.shown;
        let symbols = self.symbols.clone();
        let used_outside = Arc::clone(&self.used_outside);
        let undo_state = self.undo_state;
        let viewport_frozen = Arc::clone(&self.viewport_frozen);
        let Some(run) = self.running.as_mut() else {
            return self.respond(drafting, None, None, None);
        };
        // The files as the caller lets them be read now (mitcad#4755).
        run.command.given_files(files);
        // The undo stack as the caller told it (mitcad#5228).
        run.command.given_undo(undo_state);
        // What the view shows now (mitcad#5226).
        run.command.given_shown(shown);
        // The symbol libraries as they are now (mitcad#6225).
        run.command.given_symbols(symbols);
        // The drawing before the value, when it has constraints to keep
        // (mitcad#4753).
        let unkept = (!drafting.constraints.is_empty()).then(|| drafting.clone());
        // While an external reference is edited in place the rest of the
        // drawing is locked (mitcad#5215): a selection keeps the
        // reference's entities only, and a value that changed or erased a
        // locked entity is refused.
        let locked = drafting
            .block_edit()
            .is_some_and(|e| e.xref.is_some())
            .then(|| drafting.clone());
        let value = match value {
            Value::Selection(handles) if locked.is_some() => {
                match crate::xref::edit::unlocked(drafting, &handles) {
                    Ok(kept) => Value::Selection(kept),
                    Err(message) => return self.respond(drafting, Some(message), None, None),
                }
            }
            Value::Pick { handle, .. }
                if locked.is_some()
                    && crate::xref::edit::unlocked(drafting, &[handle]).is_err() =>
            {
                return self.respond(
                    drafting,
                    Some(crate::xref::edit::LOCKED.to_string()),
                    None,
                    None,
                );
            }
            value => value,
        };
        let Some(run) = self.running.as_mut() else {
            return self.respond(drafting, None, None, None);
        };
        let step = {
            let Running {
                command,
                space,
                viewport,
                ..
            } = &mut *run;
            let mut cx = Context {
                drafting: &mut *drafting,
                space,
                viewport: *viewport,
                parameters: &*parameters,
                used_outside: &used_outside,
                viewport_frozen: viewport_frozen.as_slice(),
            };
            command.take(value.clone(), &mut cx)
        };
        let step = match (step, &locked) {
            (Ok(_), Some(before)) if crate::xref::edit::locked_changed(before, drafting) => {
                Err(crate::xref::edit::LOCKED.to_string())
            }
            (step, _) => step,
        };
        match step {
            Ok(step) => {
                // The constraints kept through what the value did: the
                // groups it edited solved again, those on what it removed
                // removed and counted.
                let kept = unkept
                    .as_ref()
                    .map(|b| crate::constraint::keep_counted(b, drafting))
                    .unwrap_or_default();
                // The groups that could not follow it said too
                // (mitcad#4753): their constraints are drawn conflicting.
                let note = [
                    run.command.note(),
                    crate::constraint::removed_message(kept.removed),
                    crate::constraint::unsolved_message(kept.unsolved),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();
                let note = (!note.is_empty()).then(|| note.join(" "));
                self.report = run.command.report();
                if let Value::Point(p) = value {
                    self.last_point = Some(p);
                }
                self.snap = None;
                self.tracking.clear();
                // What a command took is the previous selection
                // (mitcad#4739).
                if let Value::Selection(handles) = &value {
                    CommandLine::selection_taken(&mut self.selection, run.def.id, handles);
                }
                run.taken.push(Taken::Value(value));
                match step {
                    Step::Next => self.respond(drafting, note, None, None),
                    Step::Done => {
                        let (ended, before) = self.finish_running(drafting, Ending::Finished);
                        self.respond(drafting, note, ended, before)
                    }
                }
            }
            Err(message) => {
                // The command may have changed the drawing before it
                // refused: give it what it took again from its start.
                let taken = run.taken.clone();
                let message = match self.replay(drafting, taken) {
                    Ok(()) => message,
                    Err(other) => other,
                };
                self.respond(drafting, Some(message), None, None)
            }
        }
    }

    /// Takes back the running command's last value: a point modifier's
    /// point first, else the command starts again from the drawing it
    /// started on and is given what it took but its last value.
    fn back(&mut self, drafting: &mut Drafting) -> Response {
        self.snap = None;
        self.tracking.clear();
        match self.modifier {
            Some(Modifier::From(Some(_))) => {
                self.modifier = Some(Modifier::From(None));
                return self.respond(drafting, None, None, None);
            }
            Some(Modifier::MidBetween(Some(_))) => {
                self.modifier = Some(Modifier::MidBetween(None));
                return self.respond(drafting, None, None, None);
            }
            Some(_) => {
                self.modifier = None;
                return self.respond(drafting, None, None, None);
            }
            None => {}
        }
        let Some(run) = self.running.as_ref() else {
            return self.respond(drafting, None, None, None);
        };
        let mut taken = run.taken.clone();
        let Some(last) = taken.iter().rposition(|t| matches!(t, Taken::Value(_))) else {
            // Nothing to take back at the first step.
            return self.respond(drafting, None, None, None);
        };
        taken.remove(last);
        let message = self.replay(drafting, taken).err();
        self.respond(drafting, message, None, None)
    }

    /// Starts the running command again from the drawing it started on
    /// and gives it `taken`, the transparent commands' runs too. A command
    /// that refuses a value it took before ends, the drawing as it was
    /// when it started.
    fn replay(&mut self, drafting: &mut Drafting, taken: Vec<Taken>) -> Result<(), String> {
        let givens = self.givens(true);
        let parameters = Arc::clone(&self.parameters);
        let used_outside = Arc::clone(&self.used_outside);
        let viewport_frozen = Arc::clone(&self.viewport_frozen);
        let Some(run) = self.running.as_mut() else {
            return Ok(());
        };
        *drafting = run.start.clone();
        run.command = run.fresh(givens);
        run.taken = taken;
        let fed = {
            let Running {
                command,
                space,
                viewport,
                taken,
                start_point,
                ..
            } = &mut *run;
            let mut cx = Context {
                drafting: &mut *drafting,
                space,
                viewport: *viewport,
                parameters: &*parameters,
                used_outside: &used_outside,
                viewport_frozen: viewport_frozen.as_slice(),
            };
            feed(command.as_mut(), &mut cx, taken, *start_point)
        };
        let Ok(last_point) = fed else {
            let start_point = run.start_point;
            *drafting = run.start.clone();
            // A transparent command's: the command it ran in goes on.
            self.running = self.outer.take();
            self.last_point = start_point;
            self.modifier = None;
            return Err("The command could not take its values again and was ended.".to_string());
        };
        self.last_point = last_point;
        Ok(())
    }

    /// What a command is given as it starts again (mitcad#5542: also a
    /// preview's run, which reads no files).
    fn givens(&self, files: bool) -> Givens {
        Givens {
            clipboard: self.clipboard.clone(),
            files: self.files.clone().filter(|_| files),
            undo_state: self.undo_state,
            shown: self.shown,
            symbols: self.symbols.clone(),
        }
    }

    /// Ends the running command, what it did staying: a transparent one
    /// goes into the command it ran in, which goes on; any other's undo
    /// step is returned.
    fn finish_running(
        &mut self,
        drafting: &Drafting,
        ending: Ending,
    ) -> (Option<Ending>, Option<Drafting>) {
        self.snap = None;
        self.tracking.clear();
        self.modifier = None;
        let Some(run) = self.running.take() else {
            return (None, None);
        };
        // A view command's change, when it finished (Esc leaves the view).
        self.view = match ending {
            Ending::Finished => run.command.view(),
            Ending::Cancelled => None,
        };
        // A copy command's clip, when it finished (mitcad#4750).
        self.copied = match ending {
            Ending::Finished => run.command.copied(),
            Ending::Cancelled => None,
        };
        if let Some(clip) = &self.copied {
            self.clipboard = Some(Arc::new(clip.clone()));
        }
        // What a selection command found (mitcad#5216): the selection, and
        // the selection of the command it ran in, which Enter gives it.
        if ending == Ending::Finished
            && let Some((found, append)) = run.command.selects()
        {
            self.selection.found(found, append);
        }
        // A plot's sheets, when it finished (mitcad#4756).
        // The file an Open Reference opens, when it finished (mitcad#5215).
        self.open = match ending {
            Ending::Finished => run.command.opened(),
            Ending::Cancelled => None,
        };
        self.plot = match ending {
            Ending::Finished => run.command.plot(),
            Ending::Cancelled => None,
        };
        // What U, Undo or Redo asks of the undo stack, when it finished
        // (mitcad#5228): Mark and Back are the command line's.
        self.undo_request = match ending {
            Ending::Finished => run.command.undo(),
            Ending::Cancelled => None,
        };
        match self.undo_request {
            Some(UndoRequest::Mark) => {
                self.marks.push(self.undo_state.depth);
                self.undo_request = None;
            }
            Some(UndoRequest::Back { steps }) => {
                self.marks.pop();
                self.undo_request = (steps > 0).then_some(UndoRequest::Undo { steps });
            }
            _ => {}
        }
        self.undo_state.mark = self.marks.last().copied();
        // A layer command's viewport freeze, when it finished
        // (mitcad#5224).
        self.viewport_layers = match ending {
            Ending::Finished => run.command.viewport_layers(),
            Ending::Cancelled => None,
        };
        // A Recover's file, when it finished (mitcad#5229).
        self.recover = match ending {
            Ending::Finished => run.command.recover(),
            Ending::Cancelled => None,
        };
        if let Some(mut outer) = self.outer.take() {
            let values = run.values();
            outer.taken.push(Taken::Transparent {
                def: run.def,
                values,
            });
            self.running = Some(outer);
            return (Some(ending), None);
        }
        let before = Some(run.start).filter(|start| *start != *drafting);
        (Some(ending), before)
    }

    /// Esc: ends the running command (a transparent one alone), what it
    /// did staying.
    fn end_one(&mut self, drafting: &Drafting) -> (Option<Ending>, Option<Drafting>) {
        self.finish_running(drafting, Ending::Cancelled)
    }

    /// Ends every running command, a transparent one and the one it runs
    /// in, what they did staying.
    fn end_all(&mut self, drafting: &Drafting) -> (Option<Ending>, Option<Drafting>) {
        let (mut ended, mut before) = self.end_one(drafting);
        if self.running.is_some() {
            (ended, before) = self.end_one(drafting);
        }
        (ended, before)
    }

    fn respond(
        &self,
        drafting: &Drafting,
        message: Option<String>,
        ended: Option<Ending>,
        before: Option<Drafting>,
    ) -> Response {
        let units = drafting.units();
        let prompt = self.effective_request(drafting).map(|r| PromptView {
            ask: r.ask,
            prompt: r.prompt,
            default: self.selection_default(r.ask).or_else(|| {
                r.default
                    .as_ref()
                    .map(|d| show_value(d, &r.options, units))
                    .filter(|shown| !shown.is_empty())
            }),
            options: r.options,
            base: r.base,
            snap: self.snap,
            tracking: self.tracking.clone(),
            selected: self.selection.len(),
            mark: r.mark,
            rich: r.rich,
            types: r.types.iter().map(|t| (*t).to_string()).collect(),
        });
        Response {
            command: self.running().map(str::to_string),
            outer: self.outer.as_ref().map(|r| r.def.id.to_string()),
            prompt,
            message,
            ended,
            before,
            view: None,
            report: None,
            clipboard: None,
            plot: None,
            undo_request: None,
            history: Vec::new(),
            viewport_layers: None,
            recover: None,
            open: None,
        }
    }
}

/// Why a click does not answer a request.
fn not_a_click(ask: Ask) -> String {
    match ask {
        Ask::Distance | Ask::Angle => {
            "Type the value: this step has no point to measure from.".to_string()
        }
        Ask::Selection => "Select the entities in the view.".to_string(),
        _ => "This step takes no point: type the value.".to_string(),
    }
}

/// A value as typed, in the drawing's formats, to show a default.
fn show_value(value: &Value, options: &[CommandOption], units: &DrawingUnits) -> String {
    match value {
        Value::Point([x, y]) => format!("{},{}", units.show_length(*x), units.show_length(*y)),
        Value::Distance(d) => units.show_length(*d),
        Value::Number(n) => show_number(*n),
        Value::Angle(a) => units.show_angle(*a),
        Value::Text(t) => t.clone(),
        Value::Selection(h) => h.len().to_string(),
        Value::Pick { at: [x, y], .. } => {
            format!("{},{}", units.show_length(*x), units.show_length(*y))
        }
        Value::Option(id) => options
            .iter()
            .find(|o| &o.id == id)
            .map_or_else(|| id.clone(), |o| o.name.clone()),
        Value::Enter => String::new(),
    }
}
