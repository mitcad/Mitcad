// SPDX-License-Identifier: MIT
//! Hatch and Gradient (mitcad#4746): a hatch inside the area around a
//! picked point (its islands with it) or inside selected objects, with a
//! pattern of the library ([`crate::hatch::library`]), a solid fill, a
//! user-defined pattern of parallel lines or a gradient.
//!
//! - Each point picked (or each selection) adds its loops to the hatch of
//!   this run; Enter ends. A point already inside it is refused.
//! - Options: Select objects (and back with Pick internal point), Pattern
//!   (a pattern's name, `SOLID`, `USER` or a gradient's name), Scale and
//!   Angle, Spacing and Double for a user-defined pattern, Islands
//!   (normal, outer, ignore) and Associative. A changed setting starts a
//!   new hatch at the next pick.
//! - The hatch is drawn behind the other entities of its space and is
//!   associative by default: its loops follow their sources
//!   ([`crate::hatch::follow`]).
//! - Gradient is the same command starting with the linear gradient.

use mitcad_geom2d::geometry::P2;

use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{Color, EntityKind, GRADIENT_NAMES, Gradient, Hatch, HatchLoop};
use crate::handle::Handle;
use crate::hatch::boundary::{Islands, NO_SPACE, loops_at, loops_of};
use crate::hatch::follow::link_sources;
use crate::hatch::library;
use crate::query::Spatial;
use crate::space::{Drafting, SpaceId};

/// The pattern a new hatch starts with.
pub const DEFAULT_PATTERN: &str = "ANSI31";

/// The gradient Gradient starts with.
pub const DEFAULT_GRADIENT: &str = "LINEAR";

/// What a hatch is filled with.
#[derive(Clone, Debug, PartialEq)]
enum Fill {
    Pattern(String),
    Solid,
    User,
    Gradient(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Pick,
    Select,
    Pattern,
    Scale,
    Angle,
    Spacing,
    Double,
    Islands,
}

/// The commands `hatch` and `gradient`.
#[derive(Clone)]
pub struct HatchCommand {
    fill: Fill,
    scale: f64,
    /// Radians.
    angle: f64,
    /// A user-defined pattern's spacing in the space's unit; the sheets'
    /// hatch spacing when not given.
    spacing: Option<f64>,
    double: bool,
    associative: bool,
    islands: Islands,
    stage: Stage,
    /// Where a setting's step goes back to: picking or selecting.
    back_to: Stage,
    /// The hatch this run makes.
    hatch: Option<Handle>,
}

impl HatchCommand {
    fn new(fill: Fill) -> HatchCommand {
        HatchCommand {
            fill,
            scale: 1.0,
            angle: 0.0,
            spacing: None,
            double: false,
            associative: true,
            islands: Islands::Normal,
            stage: Stage::Pick,
            back_to: Stage::Pick,
            hatch: None,
        }
    }

    fn spacing_in(&self, drafting: &Drafting, space: &SpaceId) -> f64 {
        self.spacing
            .unwrap_or_else(|| library::DEFAULT_SPACING / drafting.mm_per_unit(space))
    }

    fn fill_name(&self) -> String {
        match &self.fill {
            Fill::Pattern(name) | Fill::Gradient(name) => name.clone(),
            Fill::Solid => library::SOLID.to_string(),
            Fill::User => "USER".to_string(),
        }
    }

    /// The options of the picking and selecting steps.
    fn with_options(&self, request: Request) -> Request {
        let mut request = request.option("pattern", "Pattern");
        request = match self.fill {
            Fill::Pattern(_) => request.option("scale", "Scale").option("angle", "Angle"),
            Fill::User => request
                .option("spacing", "Spacing")
                .option("double", "Double")
                .option("angle", "Angle"),
            Fill::Gradient(_) => request.option("angle", "Angle"),
            Fill::Solid => request,
        };
        request.option("islands", "Islands").option(
            "associative",
            if self.associative {
                "Not associative"
            } else {
                "Associative"
            },
        )
    }

    /// Takes an option of a step.
    fn option(&mut self, id: &str) -> Result<Step, String> {
        let setting = match (self.stage, id) {
            (Stage::Double, "yes" | "no") => {
                self.double = id == "yes";
                self.stage = self.back_to;
                true
            }
            (Stage::Islands, "normal" | "outer" | "ignore") => {
                self.islands = match id {
                    "outer" => Islands::Outer,
                    "ignore" => Islands::Ignore,
                    _ => Islands::Normal,
                };
                self.stage = self.back_to;
                true
            }
            (Stage::Pick | Stage::Select, "select") => {
                self.stage = Stage::Select;
                self.back_to = Stage::Select;
                false
            }
            (Stage::Pick | Stage::Select, "pick") => {
                self.stage = Stage::Pick;
                self.back_to = Stage::Pick;
                false
            }
            (Stage::Pick | Stage::Select, "associative") => {
                self.associative = !self.associative;
                true
            }
            (Stage::Pick | Stage::Select, step) => {
                self.stage = match step {
                    "pattern" => Stage::Pattern,
                    "scale" => Stage::Scale,
                    "angle" => Stage::Angle,
                    "spacing" => Stage::Spacing,
                    "double" => Stage::Double,
                    "islands" => Stage::Islands,
                    _ => return Err("This step has no such option.".to_string()),
                };
                false
            }
            _ => return Err("This step has no such option.".to_string()),
        };
        if setting {
            // The next pick starts a hatch of the new settings.
            self.hatch = None;
        }
        Ok(Step::Next)
    }

    /// A setting taken: back to picking or selecting, the next pick a new
    /// hatch.
    fn set(&mut self) -> Result<Step, String> {
        self.stage = self.back_to;
        self.hatch = None;
        Ok(Step::Next)
    }

    /// A new hatch of these settings.
    fn hatch_of(
        &self,
        loops: Vec<HatchLoop>,
        seed: Option<P2>,
        drafting: &Drafting,
        space: &SpaceId,
    ) -> Hatch {
        let mut hatch = Hatch {
            pattern: String::new(),
            solid: false,
            associative: self.associative,
            style: self.islands.style(),
            pattern_type: 1,
            angle: 0.0,
            scale: 1.0,
            double: false,
            loops,
            pattern_lines: Vec::new(),
            seeds: seed.into_iter().collect(),
            gradient: None,
        };
        match &self.fill {
            Fill::Solid => {
                hatch.pattern = library::SOLID.to_string();
                hatch.solid = true;
            }
            Fill::Gradient(name) => {
                hatch.pattern = library::SOLID.to_string();
                hatch.solid = true;
                hatch.gradient = Some(Gradient {
                    name: name.clone(),
                    angle: self.angle,
                    shift: 0.0,
                    one_color: false,
                    tint: 0.0,
                    // Blue to yellow, by index.
                    colors: vec![Color::Index(5), Color::Index(2)],
                });
            }
            Fill::User => {
                let spacing = self.spacing_in(drafting, space);
                hatch.pattern = library::USER.to_string();
                hatch.pattern_type = 0;
                hatch.angle = self.angle;
                hatch.double = self.double;
                hatch.pattern_lines = library::user_lines(self.angle, spacing, self.double);
            }
            Fill::Pattern(name) => {
                let custom = library::find(name).is_some_and(|(_, user)| user);
                hatch.pattern = name.clone();
                hatch.pattern_type = if custom { 2 } else { 1 };
                hatch.angle = self.angle;
                hatch.scale = self.scale;
                hatch.pattern_lines = library::pattern_lines(
                    name,
                    self.angle,
                    self.scale,
                    drafting.mm_per_unit(space),
                )
                .unwrap_or_default();
            }
        }
        hatch
    }

    /// Adds loops to this run's hatch, made first when there is none.
    fn put(
        &mut self,
        loops: Vec<HatchLoop>,
        seed: Option<P2>,
        cx: &mut Context<'_>,
    ) -> Result<(), String> {
        let handle = match self.hatch {
            Some(h) => {
                let store = cx
                    .drafting
                    .space_mut(cx.space)
                    .ok_or_else(|| NO_SPACE.to_string())?;
                store.modify(h, move |e| {
                    if let EntityKind::Hatch(hatch) = &mut e.kind {
                        hatch.loops.extend(loops);
                        hatch.seeds.extend(seed);
                    }
                });
                h
            }
            None => {
                let hatch = self.hatch_of(loops, seed, cx.drafting, cx.space);
                let common = cx.drafting.new_common();
                let h = cx
                    .drafting
                    .add(cx.space, common, EntityKind::Hatch(hatch))
                    .ok_or_else(|| NO_SPACE.to_string())?;
                if let Some(store) = cx.drafting.space_mut(cx.space) {
                    // Behind the entities it fills between.
                    store.send_to_back(h);
                }
                self.hatch = Some(h);
                h
            }
        };
        if self.associative {
            link_sources(cx.drafting, cx.space, handle);
        }
        Ok(())
    }
}

/// A new run of Hatch.
pub fn make_hatch() -> Box<dyn Command> {
    Box::new(HatchCommand::new(Fill::Pattern(
        DEFAULT_PATTERN.to_string(),
    )))
}

/// A new run of Gradient.
pub fn make_gradient() -> Box<dyn Command> {
    Box::new(HatchCommand::new(Fill::Gradient(
        DEFAULT_GRADIENT.to_string(),
    )))
}

/// Whether a scale or a spacing is a length above 0.
fn positive(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// The fill a typed name names.
fn fill_of(name: &str) -> Result<Fill, String> {
    let n = name.trim();
    if library::is_solid(n) {
        return Ok(Fill::Solid);
    }
    if library::is_user(n) {
        return Ok(Fill::User);
    }
    if let Some(g) = GRADIENT_NAMES.iter().find(|g| g.eq_ignore_ascii_case(n)) {
        return Ok(Fill::Gradient((*g).to_string()));
    }
    match library::find(n) {
        Some((def, _)) => Ok(Fill::Pattern(def.name)),
        None => Err(format!("No hatch pattern is called “{n}”.")),
    }
}

impl Command for HatchCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        match self.stage {
            Stage::Pick => self.with_options(
                Request::new(Ask::Point, "Pick an internal point")
                    .option("select", "Select objects"),
            ),
            Stage::Select => self.with_options(
                Request::new(Ask::Selection, "Select objects")
                    .option("pick", "Pick internal point"),
            ),
            Stage::Pattern => Request::new(Ask::Text, "Pattern name, SOLID, USER or a gradient")
                .default(Value::Text(self.fill_name())),
            Stage::Scale => {
                Request::new(Ask::Number, "Pattern scale").default(Value::Number(self.scale))
            }
            Stage::Angle => {
                Request::new(Ask::Angle, "Pattern angle").default(Value::Angle(self.angle))
            }
            Stage::Spacing => Request::new(Ask::Distance, "Line spacing")
                .default(Value::Distance(self.spacing_in(drafting, space))),
            Stage::Double => Request::new(Ask::Choice, "Crossed lines")
                .option("yes", "Yes")
                .option("no", "No")
                .default(Value::Option(
                    if self.double { "yes" } else { "no" }.to_string(),
                )),
            Stage::Islands => Request::new(Ask::Choice, "Island detection")
                .option("normal", "Normal")
                .option("outer", "Outer")
                .option("ignore", "Ignore")
                .default(Value::Option(
                    match self.islands {
                        Islands::Normal => "normal",
                        Islands::Outer => "outer",
                        Islands::Ignore => "ignore",
                    }
                    .to_string(),
                )),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Stage::Pick | Stage::Select, Value::Enter) => Ok(Step::Done),
            (_, Value::Option(id)) => self.option(&id),
            (Stage::Pick, Value::Point(p)) => {
                let already = self.hatch.is_some_and(|h| {
                    cx.drafting
                        .space(cx.space)
                        .and_then(|s| s.get(h))
                        .is_some_and(|e| e.distance(p) == 0.0)
                });
                if already {
                    return Err("The point is already inside the hatch.".to_string());
                }
                let loops = loops_at(cx.drafting, cx.space, p, self.islands)?;
                self.put(loops, Some(p), cx)?;
                Ok(Step::Next)
            }
            (Stage::Select, Value::Selection(handles)) => {
                if handles.is_empty() {
                    return Err("Select the objects that bound the area.".to_string());
                }
                let loops = loops_of(cx.drafting, cx.space, &handles, self.islands)?;
                self.put(loops, None, cx)?;
                Ok(Step::Next)
            }
            (Stage::Pattern, Value::Text(name)) => {
                self.fill = fill_of(&name)?;
                if self.fill == Fill::User {
                    // A user-defined pattern's spacing next.
                    self.stage = Stage::Spacing;
                    self.hatch = None;
                    return Ok(Step::Next);
                }
                self.set()
            }
            (Stage::Scale, Value::Number(s)) => {
                if !positive(s) {
                    return Err("The scale must be more than 0.".to_string());
                }
                self.scale = s;
                self.set()
            }
            (Stage::Angle, Value::Angle(a)) => {
                self.angle = a;
                self.set()
            }
            (Stage::Spacing, Value::Distance(d)) => {
                if !positive(d) {
                    return Err("The spacing must be more than 0.".to_string());
                }
                self.spacing = Some(d);
                self.stage = Stage::Double;
                self.hatch = None;
                Ok(Step::Next)
            }
            _ => Err("This step takes no such value.".to_string()),
        }
    }

    /// A pick's area found once (mitcad#5542): the step taken by a copy of
    /// the command on the drawing as it is, not by the command started
    /// again, which would find every area picked before again.
    fn preview(&self, value: &Value, cx: &mut Context<'_>) -> Option<Result<(), String>> {
        if self.stage != Stage::Pick || !matches!(value, Value::Point(_)) {
            return None;
        }
        Some(self.clone().take(value.clone(), cx).map(|_| ()))
    }
}
