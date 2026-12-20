// SPDX-License-Identifier: MIT
//! Line Type, Match Properties, Units, Variable and U, Undo and Redo typed
//! (mitcad#5228).
//!
//! - **Line Type** (`linetype`, `LT`): `?` lists the drawing's line types
//!   (wildcards), Load loads line types of MitCad's library by name
//!   (wildcards, several by commas), Set makes one current for new
//!   entities (`$CELTYPE`, [`crate::variables`]); Enter ends.
//! - **Match Properties** (`match_properties`, `MA`): a source object,
//!   then destination objects until Enter, each selection taking the
//!   source's properties ([`crate::matching`]); Settings turns each of
//!   the fourteen properties on or off for this run.
//! - **Units** (`units`, `UN`): the length format and precision, the
//!   angle format and precision, the direction of angle 0, the direction
//!   angles are measured in and the insertion unit, each with the
//!   drawing's own as its default.
//! - **Variable** (`setvar`, `SET`; a variable's name typed alone starts
//!   it): a variable's value shown as the default and a new one taken,
//!   checked as its command checks it; `?` lists them with wildcards.
//! - **U**, **Undo** (a number of commands, Mark and Back) and **Redo**:
//!   what the app's Undo and Redo do, asked of the app through the
//!   response ([`UndoRequest`]): the undo stack is the design's, not the
//!   command line's.

use serde::Serialize;

use super::pick::picked;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::handle::Handle;
use crate::inquiry::{Report, ReportRow};
use crate::layers::MatchProperty;
use crate::properties::GeometryValue;
use crate::purge::wildcard;
use crate::space::{Drafting, SpaceId};
use crate::units::{AngleFormat, DrawingUnits, LengthFormat, unit_by_name, unit_name};
use crate::variables;

/// The undo stack as the command line is told it before an input: how
/// many steps Undo can take back, whether Redo has one, and the last
/// mark Undo's Mark set (an undo depth).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UndoState {
    pub depth: usize,
    pub redo: bool,
    pub mark: Option<usize>,
}

/// What U, Undo and Redo ask the app's undo stack to do. The response
/// carries `undo` and `redo` (`{"action": "undo", "steps": 2}`); Mark and
/// Back are the command line's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum UndoRequest {
    /// Take back this many steps.
    Undo { steps: usize },
    /// Do the step taken back last again.
    Redo,
    /// Keep the depth now as a mark.
    Mark,
    /// Take back this many steps to the last mark, which goes.
    Back { steps: usize },
}

pub(super) fn make_linetype() -> Box<dyn Command> {
    Box::<LinetypeCommand>::default()
}

pub(super) fn make_match_properties() -> Box<dyn Command> {
    Box::new(MatchPropertiesCommand {
        source: None,
        which: MatchProperty::EVERY.to_vec(),
        settings: false,
        note: None,
    })
}

pub(super) fn make_units() -> Box<dyn Command> {
    Box::<UnitsCommand>::default()
}

pub(super) fn make_setvar() -> Box<dyn Command> {
    Box::<SetVarCommand>::default()
}

pub(super) fn make_u() -> Box<dyn Command> {
    Box::new(UndoCommand::new(UndoKind::U))
}

pub(super) fn make_undo() -> Box<dyn Command> {
    Box::new(UndoCommand::new(UndoKind::Undo))
}

pub(super) fn make_redo() -> Box<dyn Command> {
    Box::new(UndoCommand::new(UndoKind::Redo))
}

/// A row of a list report: a name and its value as text.
fn text_row(name: &str, shown: String) -> ReportRow {
    ReportRow {
        key: name.to_lowercase(),
        name: name.to_string(),
        shown: shown.clone(),
        value: GeometryValue::Text(shown),
        main: false,
    }
}

/// Whether a name matches one of comma-separated wildcard patterns.
fn matches_any(patterns: &str, name: &str) -> bool {
    patterns
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .any(|p| wildcard(p, name))
}

// --- Line Type -----------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LinetypeStep {
    #[default]
    Choose,
    List,
    Load,
    Set,
}

/// The command `linetype`.
#[derive(Default)]
pub struct LinetypeCommand {
    step: LinetypeStep,
    report: Option<Report>,
    note: Option<String>,
}

impl Command for LinetypeCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            LinetypeStep::Choose => Request::new(Ask::Choice, "Line type option")
                .option("list", "?")
                .option("load", "Load")
                .option("set", "Set"),
            LinetypeStep::List => {
                Request::new(Ask::Text, "Line types to list").default(Value::Text("*".to_string()))
            }
            LinetypeStep::Load => Request::new(Ask::Text, "Line types to load (* for all)"),
            LinetypeStep::Set => Request::new(Ask::Text, "Line type to make current")
                .default(Value::Text(variables::current_linetype(drafting))),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.report = None;
        self.note = None;
        match (self.step, value) {
            (LinetypeStep::Choose, Value::Option(id)) => {
                self.step = match id.as_str() {
                    "list" => LinetypeStep::List,
                    "load" => LinetypeStep::Load,
                    _ => LinetypeStep::Set,
                };
                Ok(Step::Next)
            }
            (LinetypeStep::Choose, Value::Enter) => Ok(Step::Done),
            (LinetypeStep::Choose, _) => Err("Choose ?, Load or Set.".to_string()),
            (LinetypeStep::List, Value::Text(patterns)) => {
                let rows: Vec<ReportRow> = cx
                    .drafting
                    .tables
                    .linetypes
                    .iter()
                    .filter(|l| matches_any(&patterns, &l.name))
                    .map(|l| text_row(&l.name, l.description.clone()))
                    .collect();
                if rows.is_empty() {
                    self.note = Some("No line type of the drawing matches.".to_string());
                } else {
                    self.report = Some(Report {
                        kind: "linetypes".to_string(),
                        rows,
                        groups: Vec::new(),
                    });
                }
                self.step = LinetypeStep::Choose;
                Ok(Step::Next)
            }
            (LinetypeStep::Load, Value::Text(patterns)) => {
                let measurement = cx.drafting.header.measurement;
                let names: Vec<&'static str> = crate::tables::linetype_library(measurement)
                    .iter()
                    .map(|(name, ..)| *name)
                    .filter(|name| matches_any(&patterns, name))
                    .collect();
                if names.is_empty() {
                    return Err(format!(
                        "The line type library has no line type “{}”.",
                        patterns.trim()
                    ));
                }
                let mut seed = cx.drafting.seed;
                for name in &names {
                    cx.drafting
                        .tables_mut()
                        .load_linetype(&mut seed, name, measurement);
                }
                cx.drafting.seed = seed;
                self.note = Some(format!("Loaded: {}.", names.join(", ")));
                self.step = LinetypeStep::Choose;
                Ok(Step::Next)
            }
            (LinetypeStep::Set, Value::Text(name)) => {
                variables::set_current_linetype(cx.drafting, &name)?;
                self.note = Some(format!(
                    "New entities take the line type {}.",
                    variables::current_linetype(cx.drafting)
                ));
                self.step = LinetypeStep::Choose;
                Ok(Step::Next)
            }
            (_, Value::Enter) => {
                self.step = LinetypeStep::Choose;
                Ok(Step::Next)
            }
            _ => Err("Type line type names.".to_string()),
        }
    }

    fn report(&self) -> Option<Report> {
        self.report.clone()
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

// --- Match Properties -------------------------------------------------------------

/// The command `match_properties`.
pub struct MatchPropertiesCommand {
    source: Option<Handle>,
    /// The properties copied, as Settings leaves them.
    which: Vec<MatchProperty>,
    /// Whether Settings is open.
    settings: bool,
    note: Option<String>,
}

impl Command for MatchPropertiesCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.source.is_none() {
            return Request::new(Ask::Entity, "Source object");
        }
        if self.settings {
            let mut request =
                Request::new(Ask::Choice, "Property to turn on or off (Enter when done)");
            for p in MatchProperty::EVERY {
                request = request.option(p.id(), p.name());
            }
            return request;
        }
        Request::new(Ask::Selection, "Destination objects").option("settings", "Settings")
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.note = None;
        let Some(source) = self.source else {
            let Some(found) = picked(&value, cx.drafting, cx.space)? else {
                return Ok(Step::Done);
            };
            self.source = Some(found.handle);
            return Ok(Step::Next);
        };
        if self.settings {
            return match value {
                Value::Option(id) => {
                    let Some(p) = MatchProperty::EVERY.into_iter().find(|p| p.id() == id) else {
                        return Err("Choose a property.".to_string());
                    };
                    let on = if let Some(at) = self.which.iter().position(|w| *w == p) {
                        self.which.remove(at);
                        false
                    } else {
                        self.which.push(p);
                        true
                    };
                    self.note = Some(format!(
                        "{} is {}.",
                        p.name(),
                        if on { "copied" } else { "not copied" }
                    ));
                    Ok(Step::Next)
                }
                _ => {
                    self.settings = false;
                    Ok(Step::Next)
                }
            };
        }
        match value {
            Value::Option(id) if id == "settings" => {
                self.settings = true;
                Ok(Step::Next)
            }
            Value::Selection(handles) => {
                self.note = Some(match_onto(cx, source, &handles, &self.which)?);
                Ok(Step::Next)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Select the destination objects.".to_string()),
        }
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

/// Copies the source's properties onto the entities of `handles` (not
/// the source, not those on locked layers): what the command line says.
fn match_onto(
    cx: &mut Context<'_>,
    source: Handle,
    handles: &[Handle],
    which: &[MatchProperty],
) -> Result<String, String> {
    let tables = std::sync::Arc::clone(&cx.drafting.tables);
    let store = cx
        .drafting
        .space(cx.space)
        .ok_or("The drawing has no such space.")?;
    let from = store
        .get(source)
        .map(|e| (**e).clone())
        .ok_or("The source object is gone.")?;
    let mut changed = Vec::new();
    let mut locked = 0;
    for h in handles.iter().copied().filter(|h| *h != source) {
        let Some(entity) = store.get(h) else {
            continue;
        };
        if tables
            .layers
            .get(entity.common.layer)
            .is_some_and(|l| l.locked)
        {
            locked += 1;
            continue;
        }
        let mut to = (**entity).clone();
        crate::matching::match_entity(&from, &mut to, which, &tables);
        changed.push(to);
    }
    let count = changed.len();
    let store = cx
        .drafting
        .space_mut(cx.space)
        .ok_or("The drawing has no such space.")?;
    for to in changed {
        store.modify(to.handle, |e| *e = to);
    }
    let mut note = match count {
        1 => "The properties were copied onto 1 object.".to_string(),
        n => format!("The properties were copied onto {n} objects."),
    };
    match locked {
        0 => {}
        1 => note.push_str(" 1 object on a locked layer was left as it is."),
        n => note.push_str(&format!(
            " {n} objects on locked layers were left as they are."
        )),
    }
    Ok(note)
}

// --- Units -----------------------------------------------------------------------

/// The length formats as Units offers them, by `$LUNITS` code.
const LENGTH_FORMATS: [(&str, &str, LengthFormat); 5] = [
    ("scientific", "Scientific", LengthFormat::Scientific),
    ("decimal", "Decimal", LengthFormat::Decimal),
    ("engineering", "Engineering", LengthFormat::Engineering),
    (
        "architectural",
        "Architectural",
        LengthFormat::Architectural,
    ),
    ("fractional", "Fractional", LengthFormat::Fractional),
];

/// The angle formats as Units offers them, by `$AUNITS` code.
const ANGLE_FORMATS: [(&str, &str, AngleFormat); 5] = [
    ("degrees", "Decimal Degrees", AngleFormat::Degrees),
    ("dms", "Deg/Min/Sec", AngleFormat::DegreesMinutesSeconds),
    ("gradians", "Grads", AngleFormat::Gradians),
    ("radians", "Radians", AngleFormat::Radians),
    ("surveyor", "Surveyor's Units", AngleFormat::Surveyor),
];

/// What the insertion unit's refusal asks for.
const NAME_A_UNIT: &str =
    "type millimeters, centimeters, meters, inches, feet or another unit's name.";

/// The command `units`: one step each, every one applied at once so
/// that the next prompt shows its values in the new formats.
#[derive(Default)]
pub struct UnitsCommand {
    step: usize,
}

/// Units whose angles are measured from the x axis counter-clockwise:
/// the direction of angle 0 is.
fn absolute(units: &DrawingUnits) -> DrawingUnits {
    DrawingUnits {
        angle_base: 0.0,
        angle_clockwise: false,
        ..*units
    }
}

/// A precision as typed: 0 to 8 decimal places.
fn precision(value: f64) -> Result<u8, String> {
    if value.fract() == 0.0 && (0.0..=8.0).contains(&value) {
        Ok(value as u8)
    } else {
        Err("A precision is 0 to 8 decimal places.".to_string())
    }
}

impl Command for UnitsCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        let units = drafting.units();
        match self.step {
            0 => {
                let mut r = Request::new(Ask::Choice, "Length format");
                for (id, name, format) in LENGTH_FORMATS {
                    r = r.option(id, name);
                    if format == units.length_format {
                        r = r.default(Value::Option(id.to_string()));
                    }
                }
                r
            }
            1 => Request::new(Ask::Number, "Length precision (decimal places)")
                .default(Value::Number(f64::from(units.length_precision))),
            2 => {
                let mut r = Request::new(Ask::Choice, "Angle format");
                for (id, name, format) in ANGLE_FORMATS {
                    r = r.option(id, name);
                    if format == units.angle_format {
                        r = r.default(Value::Option(id.to_string()));
                    }
                }
                r
            }
            3 => Request::new(Ask::Number, "Angle precision (decimal places)")
                .default(Value::Number(f64::from(units.angle_precision))),
            4 => {
                let base = absolute(units).show_angle(units.angle_base);
                Request::new(Ask::Text, "Direction of angle 0").default(Value::Text(base))
            }
            5 => {
                let id = if units.angle_clockwise {
                    "clockwise"
                } else {
                    "counterclockwise"
                };
                Request::new(Ask::Choice, "Angles measured")
                    .option("counterclockwise", "Counterclockwise")
                    .option("clockwise", "Clockwise")
                    .default(Value::Option(id.to_string()))
            }
            _ => Request::new(Ask::Text, "Insertion unit")
                .default(Value::Text(unit_name(units.unit).to_string())),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let units = *cx.drafting.units();
        let mut new = units;
        let mut measurement = None;
        match (self.step, value) {
            (0, Value::Option(id)) => {
                new.length_format = LENGTH_FORMATS
                    .iter()
                    .find(|(i, ..)| *i == id)
                    .map(|(.., f)| *f)
                    .ok_or("Choose a length format.")?;
            }
            (1, Value::Number(n)) => new.length_precision = precision(n)?,
            (2, Value::Option(id)) => {
                new.angle_format = ANGLE_FORMATS
                    .iter()
                    .find(|(i, ..)| *i == id)
                    .map(|(.., f)| *f)
                    .ok_or("Choose an angle format.")?;
            }
            (3, Value::Number(n)) => new.angle_precision = precision(n)?,
            (4, Value::Text(t)) => {
                new.angle_base = absolute(&units)
                    .parse_angle(&t)
                    .ok_or_else(|| format!("“{}” is no angle.", t.trim()))?;
            }
            (5, Value::Option(id)) => new.angle_clockwise = id == "clockwise",
            (6, Value::Text(t)) => {
                let unit = unit_by_name(&t)
                    .ok_or_else(|| format!("“{}” is no unit: {NAME_A_UNIT}", t.trim()))?;
                new.unit = unit;
                measurement = Some(crate::header::Measurement::of(unit));
            }
            (0 | 2 | 5, _) => return Err("Choose one of the options.".to_string()),
            (1 | 3, _) => return Err("Type a number of decimal places.".to_string()),
            _ => return Err("Type a value.".to_string()),
        }
        if new != units || measurement.is_some_and(|m| m != cx.drafting.header.measurement) {
            let header = cx.drafting.header_mut();
            header.units = new;
            if let Some(m) = measurement {
                header.measurement = m;
            }
        }
        self.step += 1;
        Ok(if self.step > 6 {
            Step::Done
        } else {
            Step::Next
        })
    }
}

// --- Variable ------------------------------------------------------------------

/// The command `setvar`.
#[derive(Default)]
pub struct SetVarCommand {
    /// The variable being set.
    name: Option<String>,
    /// Whether `?` was chosen: the names to list are asked.
    listing: bool,
    report: Option<Report>,
    note: Option<String>,
}

impl Command for SetVarCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.listing {
            return Request::new(Ask::Text, "Variables to list")
                .default(Value::Text("*".to_string()));
        }
        match &self.name {
            None => Request::new(Ask::Text, "Variable name").option("list", "?"),
            Some(name) => {
                let request = Request::new(Ask::Text, &format!("New value for {name}"));
                match variables::value(drafting, name) {
                    Some(v) if !v.is_empty() => request.default(Value::Text(v)),
                    _ => request,
                }
            }
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        self.report = None;
        self.note = None;
        if self.listing {
            let patterns = match value {
                Value::Text(t) => t,
                _ => "*".to_string(),
            };
            let rows: Vec<ReportRow> = variables::names(cx.drafting)
                .into_iter()
                .filter(|n| matches_any(&patterns, n))
                .filter_map(|n| {
                    let v = variables::value(cx.drafting, &n)?;
                    let shown = if variables::read_only(&n) {
                        format!("{v} (shown only)")
                    } else {
                        v
                    };
                    Some(text_row(&n, shown))
                })
                .collect();
            if rows.is_empty() {
                self.note = Some("No variable matches.".to_string());
            } else {
                self.report = Some(Report {
                    kind: "variables".to_string(),
                    rows,
                    groups: Vec::new(),
                });
            }
            return Ok(Step::Done);
        }
        let Some(name) = self.name.clone() else {
            return match value {
                Value::Option(id) if id == "list" => {
                    self.listing = true;
                    Ok(Step::Next)
                }
                Value::Text(typed) => {
                    let name = variables::shown_name(&typed);
                    if !variables::known(cx.drafting, &name) {
                        return Err(format!("“{name}” is no variable the drawing keeps."));
                    }
                    if variables::read_only(&name) {
                        let v = variables::value(cx.drafting, &name).unwrap_or_default();
                        self.note = Some(format!(
                            "{name} is {v}: the drawing keeps it from its file, shown only."
                        ));
                        return Ok(Step::Done);
                    }
                    self.name = Some(name);
                    Ok(Step::Next)
                }
                Value::Enter => Ok(Step::Done),
                _ => Err("Type a variable's name.".to_string()),
            };
        };
        let Value::Text(typed) = value else {
            return Ok(Step::Done);
        };
        // The value it has already: nothing changes.
        let same = variables::value(cx.drafting, &name)
            .is_some_and(|v| v.eq_ignore_ascii_case(typed.trim()));
        if same {
            return Ok(Step::Done);
        }
        variables::set(cx.drafting, &name, &typed)?;
        let now = variables::value(cx.drafting, &name).unwrap_or_default();
        self.note = Some(format!("{name} is {now}."));
        Ok(Step::Done)
    }

    fn report(&self) -> Option<Report> {
        self.report.clone()
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }
}

// --- U, Undo and Redo ------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UndoKind {
    U,
    Undo,
    Redo,
}

/// The commands `u`, `undo` and `redo`.
pub struct UndoCommand {
    kind: UndoKind,
    state: UndoState,
    /// Back without a mark: whether everything is undone is asked.
    asking_all: bool,
    request: Option<UndoRequest>,
    note: Option<String>,
}

impl UndoCommand {
    fn new(kind: UndoKind) -> UndoCommand {
        UndoCommand {
            kind,
            state: UndoState::default(),
            asking_all: false,
            request: None,
            note: None,
        }
    }

    /// Take back `steps` (at most every step there is).
    fn undo_steps(&mut self, steps: usize) {
        let steps = steps.min(self.state.depth);
        if steps == 0 {
            self.note = Some("Nothing to undo.".to_string());
        } else {
            self.request = Some(UndoRequest::Undo { steps });
        }
    }
}

impl Command for UndoCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.asking_all {
            return Request::new(Ask::Choice, "No mark is set: undo everything?")
                .option("yes", "Yes")
                .option("no", "No")
                .default(Value::Option("yes".to_string()));
        }
        Request::new(Ask::Number, "Number of commands to undo")
            .option("mark", "Mark")
            .option("back", "Back")
            .default(Value::Number(1.0))
    }

    fn take(&mut self, value: Value, _cx: &mut Context<'_>) -> Result<Step, String> {
        self.request = None;
        self.note = None;
        match (self.kind, value) {
            (UndoKind::U, _) => self.undo_steps(1),
            (UndoKind::Redo, _) => {
                if self.state.redo {
                    self.request = Some(UndoRequest::Redo);
                } else {
                    self.note = Some("Nothing to redo.".to_string());
                }
            }
            (UndoKind::Undo, Value::Option(id)) if self.asking_all => {
                if id == "yes" {
                    self.undo_steps(self.state.depth);
                }
            }
            (UndoKind::Undo, Value::Number(n)) => {
                if n < 1.0 || n.fract() != 0.0 {
                    return Err("Type a whole number of 1 or more.".to_string());
                }
                self.undo_steps(n as usize);
            }
            (UndoKind::Undo, Value::Option(id)) if id == "mark" => {
                self.request = Some(UndoRequest::Mark);
                self.note = Some("Mark set: Back undoes to it.".to_string());
            }
            (UndoKind::Undo, Value::Option(id)) if id == "back" => match self.state.mark {
                Some(mark) => {
                    let steps = self.state.depth.saturating_sub(mark);
                    self.request = Some(UndoRequest::Back { steps });
                    if steps == 0 {
                        self.note = Some("Nothing to undo after the mark.".to_string());
                    }
                }
                None => {
                    self.asking_all = true;
                    return Ok(Step::Next);
                }
            },
            (UndoKind::Undo, Value::Enter) => {}
            (UndoKind::Undo, _) => {
                return Err("Type a number of commands, or choose Mark or Back.".to_string());
            }
        }
        Ok(Step::Done)
    }

    fn note(&self) -> Option<String> {
        self.note.clone()
    }

    fn at_start(&self) -> Option<Value> {
        // U and Redo ask nothing: they act at once.
        (self.kind != UndoKind::Undo).then_some(Value::Enter)
    }

    fn given_undo(&mut self, state: UndoState) {
        self.state = state;
    }

    fn undo(&self) -> Option<UndoRequest> {
        self.request
    }
}
