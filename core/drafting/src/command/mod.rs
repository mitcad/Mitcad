// SPDX-License-Identifier: MIT
//! The command state machine of the drafting commands (mitcad#4735): one
//! machine drives every drafting command, so that a person typing on the
//! command line, a click in the view, MCP and the CLI run the same
//! commands the same way.
//!
//! A command ([`Command`]) is a sequence of steps. At each step it makes a
//! [`Request`]: what it asks for ([`Ask`]: a point, a distance, an angle, a
//! number, a text, a selection or one of its options), its prompt, its
//! options, the value Enter takes ([`Request::default`]) and the point a
//! distance or an angle is measured from ([`Request::base`]). The
//! [`CommandLine`] turns what the user gives ([`Input`]: typed text, a
//! click, a selection, an option, Enter, Cancel, Back, Repeat) into one
//! [`Value`] for that request ([`read_typed`] for typed text) and hands it
//! to the command, which edits the drawing and goes on to its next step or
//! ends.
//!
//! - Typed points: absolute `x,y`, relative `@dx,dy` (from the last point
//!   given), polar `@distance<angle` and `distance<angle`, `@` alone for
//!   the last point itself, and a length alone for a point that far from
//!   the request's base towards the pointer (direct distance). `#` before
//!   coordinates marks them absolute, `*` the world's (not the user
//!   coordinate system's, [`Ucs`]: the current one of the place the
//!   command runs in, mitcad#4902, [`crate::ucs`]).
//! - Lengths and angles are read and shown in the drawing's units and
//!   formats (mitcad#4900): lengths in its unit, feet and inches typed
//!   `12'6"`, fractions `3 1/2`; angles in its angle format, from its base
//!   angle in its direction, or typed with their unit (`45d30'`, `50g`,
//!   `0.5r`, `N45dE`).
//! - Options are typed by their name or by any beginning of it that only
//!   one of them has, in any case.
//! - Back (`U` typed, or Backspace in an empty field) takes back the last
//!   value given (one polyline segment): the machine starts the command
//!   again from the drawing as it was when the command started and gives
//!   it every value but the last. The whole command stays one undo step.
//! - Cancel (Esc) ends the command; what it has done stays, and the model
//!   records it as one undo step ([`Response::before`]), as for a command
//!   that ends by itself (its last step, or Enter where it ends).
//!   Starting another command ends the running one the same way.
//! - Enter (or Space where no text is asked) with nothing typed and no
//!   command running starts the last command again (Repeat).
//! - Transparent commands (zoom, pan, settings: [`CommandDef::transparent`])
//!   run during another, typed by name or with `'` before it; the other
//!   goes on after them, and their changes are part of its undo step.
//! - At a point prompt an object snap override (`END`, `MID`, `INT`,
//!   `CEN`, …, [`SnapOverride`]) holds for the next point, and the point
//!   modifiers `FROM` (a base point, then an offset from it) and `M2P`
//!   (the middle of two points) work out the point from others.
//!
//! Commands are registered in [`Registry`] by their id (what MCP and the
//! CLI name), their name as the UI shows it, and their aliases. The draw,
//! modify and other commands of the later tickets add themselves to
//! [`COMMANDS`].

mod input;
mod line;
mod registry;
mod snap;
// Line (mitcad#4735, the first of mitcad#4740's draw commands).
mod draw_line;
// Zoom and Pan (mitcad#4737), transparent view commands.
mod view_cmds;
pub use view_cmds::{PanCommand, ViewChange, ZoomCommand};
// Grip Edit (mitcad#4739): the hot grip's stretch, move, rotate, scale
// and mirror.
mod grip;
pub use grip::GripCommand;
// The draw commands (mitcad#4740): what they share, then the commands.
mod draw;
mod draw_arc;
mod draw_circle;
mod draw_construct;
mod draw_ellipse;
mod draw_polyline;
mod draw_shapes;
mod draw_spline;
pub use draw_arc::ArcCommand;
pub use draw_circle::{CircleCommand, DonutCommand};
pub use draw_construct::{PointCommand, RayCommand, XLineCommand};
pub use draw_ellipse::EllipseCommand;
pub use draw_polyline::PolylineCommand;
pub use draw_shapes::{PolygonCommand, RectangleCommand, RevisionCloudCommand, WipeoutCommand};
pub use draw_spline::SplineCommand;
// The modify commands of the transform group (mitcad#4741): their
// selection step, the commands and Array.
mod array_cmd;
mod modify_cmds;
mod select;
pub use array_cmd::{ArrayCommand, MAX_ARRAY_ENTITIES};
pub use modify_cmds::{
    AlignCommand, DrawOrderCommand, EraseCommand, MirrorCommand, MoveCommand, RotateCommand,
    ScaleCommand, StretchCommand,
};
// The entity pick prompt of the modify commands (mitcad#4742; selection
// itself is mitcad#4739's).
pub mod pick;
// The modify commands of the geometry group (mitcad#4742): offset, trim,
// extend, fillet, chamfer, break, join, explode (of block references too,
// mitcad#4747), lengthen.
mod modify;
pub use modify::ExplodeCommand;
// Texts, leaders and tables (mitcad#4744).
mod annotate;
mod draw_text;
mod text_tools;
pub use annotate::{LeaderCommand, MAX_TABLE_CELLS, MLeaderCommand, TableCommand};
pub use draw_text::{MTextCommand, TextCommand};
pub use text_tools::{TextEditCommand, TextStyleCommand};

// Hatch and Gradient (mitcad#4746).
mod hatch_cmd;
pub use hatch_cmd::HatchCommand;

// The block commands (mitcad#4747).
mod block_cmds;
pub use block_cmds::{
    AttDefCommand, AttributeEditCommand, BlockCloseCommand, BlockCommand, BlockEditCommand,
    InsertCommand,
};
// Measure, inquiry and the clipboard (mitcad#4750).
mod clip_cmds;
mod inquiry_cmds;
// Annotation scaling (mitcad#4901): the annotation scale, an object's
// scales and the scale list.
mod annotation_cmds;
pub use annotation_cmds::{
    AnnotationResetCommand, AnnotationScaleCommand, CurrentScaleCommand, ObjectScaleCommand,
    ScaleListCommand,
};

pub use input::{
    Coord, TypedCoord, Typing, Ucs, match_option, parse_coord, parse_coord_in, parse_number,
    read_typed, read_typed_in, show_number,
};
pub use line::{CommandLine, Ending, Input, Preview, PromptView, Response};
pub use registry::{ALIASES, COMMANDS, CommandDef, NO_PREVIEW, Registry};
pub use snap::{PointModifier, SnapOverride};
// UCS and UCS Icon (mitcad#4902).
mod ucs_cmd;
pub use ucs_cmd::{UcsCommand, UcsIconCommand};

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use crate::clipboard::Clip;
use crate::handle::Handle;
use crate::inquiry::Report;
use crate::space::{Drafting, SpaceId};

/// What a step of a command asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    /// A point: typed coordinates or a click.
    Point,
    /// A length: a number, or a point measured from the request's base.
    Distance,
    /// An angle: typed in the drawing's angle format, or a point's
    /// direction from the base.
    Angle,
    /// A number that is no length or angle (a count, a factor).
    Number,
    /// A text, taken as typed.
    Text,
    /// Entities selected in the view.
    Selection,
    /// One of the request's options only.
    Choice,
    /// One entity picked at a point (mitcad#4742): a click on it in the
    /// view, or typed coordinates (the entity nearest to them). The modify
    /// commands use where it was picked (which piece to trim, which end to
    /// extend), so the point comes with it ([`Value::Pick`]).
    Entity,
}

/// An option of a request.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandOption {
    /// What the command knows it by (`close`).
    pub id: String,
    /// What the user sees and types.
    pub name: String,
}

impl CommandOption {
    pub fn new(id: &str, name: &str) -> CommandOption {
        CommandOption {
            id: id.to_string(),
            name: name.to_string(),
        }
    }
}

/// What a step of a command asks for, with its prompt and options.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub ask: Ask,
    /// The prompt, written by the command.
    pub prompt: String,
    pub options: Vec<CommandOption>,
    /// What Enter gives with nothing typed; without one Enter gives
    /// [`Value::Enter`], which the command takes as it will (often: end).
    pub default: Option<Value>,
    /// The point a distance or an angle is measured from and a direct
    /// distance goes from (the rubber band's start).
    pub base: Option<P2>,
    /// A point the step marks in the drawing area (mitcad#5221: Edit
    /// Polyline's current vertex); None for none.
    pub mark: Option<P2>,
    /// The text asked is a multiline text's, with its formatting codes
    /// (mitcad#5222): the in-place editor shows it formatted.
    pub rich: bool,
    /// The entities an [`Ask::Entity`] step takes, by their DXF type names
    /// (`LINE`, `ARC`, `LWPOLYLINE`, …; mitcad#5351); empty: any. The pick
    /// takes the nearest entity of these under the pointer, so a dimension
    /// over a side does not take the click meant for the side. At an
    /// [`Ask::Point`] step ([`Request::or_entity`], mitcad#5562) the
    /// objects a click away from a snap point takes instead of the point
    /// ([`Value::Pick`]).
    pub types: Vec<&'static str>,
}

impl Request {
    /// A request without options, default or base.
    pub fn new(ask: Ask, prompt: &str) -> Request {
        Request {
            ask,
            prompt: prompt.to_string(),
            options: Vec::new(),
            default: None,
            base: None,
            mark: None,
            rich: false,
            types: Vec::new(),
        }
    }

    /// An [`Ask::Entity`] step that takes only entities of `types` (DXF
    /// type names, [`Request::types`]).
    pub fn entity_of(prompt: &str, types: &[&'static str]) -> Request {
        Request {
            types: types.to_vec(),
            ..Request::new(Ask::Entity, prompt)
        }
    }

    /// An [`Ask::Point`] step that takes an object of `types` too
    /// (mitcad#5562): a click on one of those away from any object snap
    /// point near the pointer gives it as [`Value::Pick`]
    /// ([`pick::object_at`]); a click on a snap point, typed coordinates,
    /// Shift or the object snaps off give the point.
    pub fn or_entity(mut self, types: &[&'static str]) -> Request {
        self.types = types.to_vec();
        self
    }

    /// Marks the text asked as a multiline text's (mitcad#5222).
    pub fn rich(mut self) -> Request {
        self.rich = true;
        self
    }

    pub fn option(mut self, id: &str, name: &str) -> Request {
        self.options.push(CommandOption::new(id, name));
        self
    }

    pub fn default(mut self, value: Value) -> Request {
        self.default = Some(value);
        self
    }

    pub fn base(mut self, base: Option<P2>) -> Request {
        self.base = base;
        self
    }

    /// Marks a point in the drawing area ([`Request::mark`]).
    pub fn mark(mut self, mark: Option<P2>) -> Request {
        self.mark = mark;
        self
    }
}

/// A value given to a step of a command.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum Value {
    /// A point in the space's coordinates: the drawing's unit (a sheet's
    /// paper space: millimetres).
    Point(P2),
    /// In the space's unit.
    Distance(f64),
    /// Radians, counter-clockwise.
    Angle(f64),
    Number(f64),
    Text(String),
    Selection(Vec<Handle>),
    /// An option, by its id.
    Option(String),
    /// Enter with nothing typed at a request without a default.
    Enter,
    /// An entity picked at a point ([`Ask::Entity`]; a typed point there
    /// is a [`Value::Point`], which [`pick::picked`] turns into the entity
    /// nearest to it); at a point step that takes an object too
    /// ([`Request::or_entity`], mitcad#5562) the object clicked.
    Pick {
        handle: Handle,
        at: P2,
    },
}

/// What a command does after taking a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// It asks for its next value.
    Next,
    /// It has finished; what it did stays.
    Done,
}

/// What a command works on: the drawing and the space it was started in.
pub struct Context<'a> {
    pub drafting: &'a mut Drafting,
    pub space: &'a SpaceId,
    /// The model space viewport it was started in (mitcad#4902; its
    /// space is then the model space, in the viewport's user coordinate
    /// system); None elsewhere.
    pub viewport: Option<u32>,
    /// The design's parameters, which dimensional constraints'
    /// expressions use (mitcad#4753).
    pub parameters: &'a dyn mitcad_expr::Lookup,
    /// The table entries the drawing uses outside its drafting data
    /// (mitcad#4757: the layers its sheets' model space views freeze),
    /// which Purge keeps.
    pub used_outside: &'a std::collections::BTreeSet<Handle>,
    /// The layers frozen in the model space viewport it was started in
    /// (mitcad#5224: what a layer state saved there keeps as its VP
    /// Freeze); empty elsewhere.
    pub viewport_frozen: &'a [Handle],
}

/// A drafting command: a sequence of requests, each answered by one value.
///
/// The machine gives a command its values again from the start of the
/// command after a refusal and after Back, so a command's work must
/// follow from the drawing it starts on and the values it is given alone
/// (no clock, no randomness, nothing kept outside the drawing and the
/// command). `Send`, so that the model can keep a command line running
/// between JSON commands (mitcad#4735).
pub trait Command: Send {
    /// What the current step asks for, in the drawing as it is now.
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request;

    /// Takes the current step's value: edits the drawing and goes on or
    /// ends. A refusal says in words why the value does not do; the
    /// machine then puts the drawing back as it was before the value and
    /// asks the same step again.
    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String>;

    /// What it asks the view to do when it has ended (a view command's
    /// zoom or pan, mitcad#4737); None for a command that draws.
    fn view(&self) -> Option<ViewChange> {
        None
    }

    /// What a measure or an inquiry reports after its last value
    /// (mitcad#4750); None for a command that reports nothing. Worked out
    /// from its values alone, as the rest of the command is.
    fn report(&self) -> Option<Report> {
        None
    }

    /// What a copy command that has finished puts on the clipboard
    /// (mitcad#4750); None for any other command.
    fn copied(&self) -> Option<Clip> {
        None
    }

    /// The clipboard as the command starts (and starts again), for a paste
    /// command (mitcad#4750); other commands pass it over.
    fn given_clipboard(&mut self, _clip: Option<Arc<Clip>>) {}

    /// Where an external reference command reads drawing files
    /// (mitcad#4755), as the command starts, starts again and is given a
    /// value; None where the caller lets the command line read none.
    /// Other commands pass it over.
    fn given_files(&mut self, _files: Option<Arc<crate::xref::XrefFiles>>) {}

    /// What the command line says after the value it took last
    /// (mitcad#4753: how many constraints a command deleted, how a
    /// constraint's group stands); None for nothing. Worked out from its
    /// values alone, as the rest of the command is.
    fn note(&self) -> Option<String> {
        None
    }

    /// What a plot that has finished asks the app to print (mitcad#4756):
    /// the sheets for the system's printer; None for any other command.
    fn plot(&self) -> Option<PlotRequest> {
        None
    }

    /// A value the command takes at once as it starts (mitcad#5228: U and
    /// Redo, which ask nothing); None for a command that asks first.
    fn at_start(&self) -> Option<Value> {
        None
    }

    /// The undo stack as the command starts, starts again and is given a
    /// value (mitcad#5228), for Undo; other commands pass it over.
    fn given_undo(&mut self, _state: UndoState) {}

    /// What a U, Undo or Redo that has finished asks the app's undo stack
    /// to do (mitcad#5228); None for any other command.
    fn undo(&self) -> Option<UndoRequest> {
        None
    }

    /// The selection as the command starts (and starts again), for Quick
    /// Select, which can apply to it (mitcad#5216); other commands pass it
    /// over.
    fn given_selection(&mut self, _handles: &[Handle]) {}

    /// What a selection command that has finished selects (mitcad#5216):
    /// the entities, and whether they are added to the selection rather
    /// than taking its place; None for any other command.
    fn selects(&self) -> Option<(Vec<Handle>, bool)> {
        None
    }

    /// The layers a layer command that has finished freezes and thaws in
    /// the model space viewport it ran in (mitcad#5224); None for any
    /// other command.
    fn viewport_layers(&self) -> Option<ViewportLayers> {
        None
    }

    /// Whether it asks for nothing and runs as it starts (mitcad#5224:
    /// Thaw All Layers, Turn All Layers On), given [`Value::Enter`].
    fn at_once(&self) -> bool {
        false
    }

    /// The selection there was as the command started (mitcad#5223,
    /// noun-verb), for a command whose first step asks for something else
    /// (Write Block's source); given as it starts and starts again. Other
    /// commands pass it over (their first step takes it, or it is
    /// cleared).
    fn given_objects(&mut self, _handles: &[Handle]) {}

    /// What a Recover that has finished asks the app to open (mitcad#5229):
    /// the damaged drawing file, read as far as it can be into a new
    /// design; None for any other command.
    fn recover(&self) -> Option<RecoverRequest> {
        None
    }

    /// The drawing file an Open Reference that has finished asks the app
    /// to open in its own tab (mitcad#5215), absolute; None for any other
    /// command.
    fn opened(&self) -> Option<String> {
        None
    }

    /// What the view shows as the command starts, starts again and is
    /// given a value, in the space's coordinates (mitcad#5226: View's
    /// Save); None where the caller does not say. Other commands pass it
    /// over.
    fn given_shown(&mut self, _shown: Option<crate::named_views::ViewWindow>) {}

    /// The symbol libraries and the sheets' views (mitcad#6225), for Add
    /// Symbol, as the command starts, starts again and is given a value;
    /// None where the caller gives none. Other commands pass it over.
    fn given_symbols(&mut self, _symbols: Option<Arc<crate::symbols::SymbolSource>>) {}

    /// A request typed text at this step is read by instead of the step's
    /// own (mitcad#6225: a number alone at Add Symbol's insertion point is
    /// an angle); None reads it by the step's.
    fn typed_as(&self, _text: &str) -> Option<Request> {
        None
    }

    /// A preview of its own (mitcad#5542) for a step whose work is slow to
    /// give again: does on `cx`'s drawing (a copy of the drawing as it is
    /// now, with what the command has done) a quick form of what the step
    /// would do with `value`, the pointer's, from the command as it is.
    /// None for the command line's own preview: the command started again
    /// on a copy of the drawing it started on, given what it took and
    /// then `value`. Err: the step refuses the value, in words.
    fn preview(&self, _value: &Value, _cx: &mut Context<'_>) -> Option<Result<(), String>> {
        None
    }
}

#[cfg(test)]
mod tests;

// The modify commands' tests (mitcad#4741).
#[cfg(test)]
mod modify_tests;

// Dimensions and dimension styles (mitcad#4745).
mod dim_cmds;

// Constraints (mitcad#4753): Geometric Constraint, Dimensional Constraint
// and Delete Constraints.
mod constraint_cmds;
pub use constraint_cmds::{
    DeleteConstraintsCommand, DimensionalConstraintCommand, GeometricConstraintCommand,
};

// External references and dynamic blocks' visibility states (mitcad#4755):
// Attach External Reference, External References and Visibility State.
mod xref_cmds;
pub use xref_cmds::{AttachXrefCommand, VisibilityStateCommand, XrefCommand};

// Plot (mitcad#4756): the sheets for the system's printer.
mod plot_cmd;
pub use plot_cmd::{PlotCommand, PlotRequest, PlotScope};
#[cfg(test)]
mod plot_cmd_tests;

// Purge, Audit and Overkill (mitcad#4757).
mod cleanup_cmds;

// A dynamic block reference's values (mitcad#5191): Dynamic Value.
mod dynamic_cmd;
pub use dynamic_cmd::DynamicValueCommand;

// Line Type, Match Properties, Units, Variable, U, Undo and Redo
// (mitcad#5228).
mod settings_cmds;
pub use settings_cmds::{
    LinetypeCommand, MatchPropertiesCommand, SetVarCommand, UndoCommand, UndoRequest, UndoState,
    UnitsCommand,
};
#[cfg(test)]
mod settings_cmds_tests;

// Quick Select and Select Similar (mitcad#5216): selections by properties.
mod select_cmds;
pub use select_cmds::{QuickSelectCommand, SelectSimilarCommand};
#[cfg(test)]
mod select_cmds_tests;

// The Layer command and the layer tools (mitcad#5224).
mod layer_cmds;
pub use layer_cmds::{ViewportLayers, color_typed, layers_named, lineweight_typed};

// Boundary, Region and the region booleans (mitcad#5218).
mod region_cmds;
pub use region_cmds::{BoundaryCommand, RegionBooleanCommand, RegionCommand};

// Raster images and PDF underlays (mitcad#5219).
mod image_cmds;
pub use image_cmds::{
    AttachImageCommand, ClipImageCommand, ImageAdjustCommand, ImageFrameCommand, PdfAdjustCommand,
    PdfOsnapCommand, TransparencyCommand, UnderlayLayersCommand,
};
#[cfg(test)]
mod image_cmds_tests;

// Edit Spline (mitcad#5220): a spline's fit and control data.
mod spline_edit_cmd;
pub use spline_edit_cmd::SplineEditCommand;
#[cfg(test)]
mod spline_edit_cmd_tests;

// Edit Polyline (mitcad#5221).
mod pedit_cmd;
pub use pedit_cmd::PeditCommand;
#[cfg(test)]
mod pedit_cmd_tests;

// Write Block (mitcad#5223): a block, objects or the drawing as a file.
mod wblock_cmd;
pub use wblock_cmd::WblockCommand;

// Convert Plot Styles (mitcad#5225): a drawing's plot style mode.
mod plot_style_cmds;
#[cfg(test)]
mod plot_style_cmds_tests;

// Recover (mitcad#5229): a damaged drawing file for the app to read into a
// new design.
mod recover_cmd;
pub use recover_cmd::{RecoverCommand, RecoverRequest};
#[cfg(test)]
mod recover_cmd_tests;

// Clip External Reference, the clip frame, Open Reference, Edit Reference
// and Close Reference (mitcad#5215).
mod xref_edit_cmds;
pub use xref_edit_cmds::{
    ClipFrameCommand, ClipXrefCommand, CloseXrefCommand, EditXrefCommand, OpenXrefCommand,
};

// View (mitcad#5226): named views saved, restored, listed and deleted.
mod named_view_cmd;
pub use named_view_cmd::ViewCommand;

// Live previews (mitcad#5542): what the running command's next step would
// do with the pointer, for each command family.
#[cfg(test)]
mod preview_tests;

// Sketch Mode's Dimension on the Model tab (mitcad#5926).
mod sketch_dim_cmd;
pub use sketch_dim_cmd::SketchDimensionCommand;
#[cfg(test)]
mod sketch_dim_cmd_tests;

// Add Symbol (mitcad#6225).
mod symbol_cmd;
pub use symbol_cmd::SymbolCommand;
