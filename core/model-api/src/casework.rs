// SPDX-License-Identifier: MIT
//! Casework (mitcad#2604, step 3; `reference/build.md`, "Casework"): a cabinet, a
//! box or a drawer of wooden panels joined by Wood Joints, made in one
//! command (`add_casework`) and one undo step.
//!
//! Each panel is a Box feature (a new body named after the part: Left
//! Side, Shelf 1, Back, …) on the XY plane, or on a construction plane
//! offset from it (hidden), sized and placed by expressions of the
//! casework's own parameters (`Cabinet1_Width`, `Cabinet1_Thickness`, …,
//! in the parameter group `Cabinet1`); the joints between them are
//! `wood_joint` features (dados, rabbets, box joints, dovetails), which
//! grow the panel into the other part and cut the other part. So the
//! casework stays parametric: changing a parameter moves and sizes every
//! panel and joint again. Shelf-pin rows (System 32: 5 mm holes 32 mm
//! apart, 37 mm from the front and the back) are cylinders cut into the
//! sides, patterned up the sides.
//!
//! The panels' axes: the width along x, the depth along y (the front at
//! y = 0, the back at y = depth), the height along z from z = 0. A box
//! feature names its faces `side3` (least x), `side1` (most x), `side0`
//! (least y), `side2` (most y), `bottom` and `top` ([`Side`]).

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::dispatch::named_enum;
use super::{ApiError, DocumentCrateOps};
use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::expr::Unit;
use mitcad_model::features::ValueInput;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::internal::build::value_in;
use mitcad_model::kernel::Kernel;

// Hinges and drawer slides from a library, placed by their mount frames
// (mitcad#2604, step 3).
mod hardware;
// Shop drawings of the wooden parts (mitcad#2604, step 5).
mod shop;

/// The most shelves of a cabinet.
pub const MAX_SHELVES: u32 = 50;

/// System 32's shelf pins: the holes' diameter, their step up the side,
/// how far the rows are from the front and the back, and how far the
/// lowest and highest holes are from the bottom and the top, mm.
pub const PIN_DIAMETER: f64 = 5.0;
pub const PIN_STEP: f64 = 32.0;
pub const PIN_ROW_INSET: f64 = 37.0;
pub const PIN_END_INSET: f64 = 64.0;

/// How much shorter and shallower than its place a shelf on pins is, on
/// each side, mm.
pub const PIN_SHELF_GAP: f64 = 1.0;

/// The most drawers of a cabinet.
pub const MAX_DRAWERS: u32 = 20;

/// How much lower a cabinet's drawer box is than its share of the
/// opening, half of it below the box, mm.
pub const DRAWER_HEADROOM: f64 = 10.0;

/// How far a cabinet's drawer box stays in front of the back, mm.
pub const DRAWER_BACK_GAP: f64 = 10.0;

/// The gap on each side of a panel in a groove cut for it, mm: the Wood
/// Joint's default clearance.
pub const CLEARANCE: f64 = mitcad_model::features::wood_joint::DEFAULT_CLEARANCE;

/// How far a groove runs on past a panel where it is open, mm.
pub const PAST: f64 = 1.0;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", deny_unknown_fields)]
    pub(crate) enum CaseworkCommand {
        "add_casework" => Add(Box<AddCasework>),
        // Shop drawings of the wooden parts (mitcad#2604, step 5).
        "add_shop_drawings" => ShopDrawings(Box<shop::AddShopDrawings>),
    }
}

/// The kind of casework.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CaseworkType {
    /// Sides, top, bottom, shelves, a back and doors.
    Cabinet,
    /// Four sides on a bottom, with a lid.
    Box,
    /// A box without a lid, with a front and room for its slides.
    Drawer,
}

impl CaseworkType {
    /// The name of its component and of its parameters (`Cabinet1_…`).
    fn word(self) -> &'static str {
        match self {
            CaseworkType::Cabinet => "Cabinet",
            CaseworkType::Box => "Box",
            CaseworkType::Drawer => "Drawer",
        }
    }

    /// In sentences.
    fn noun(self) -> &'static str {
        match self {
            CaseworkType::Cabinet => "a cabinet",
            CaseworkType::Box => "a box",
            CaseworkType::Drawer => "a drawer",
        }
    }

    /// Its panels' default thickness, mm.
    fn thickness(self) -> f64 {
        match self {
            CaseworkType::Cabinet => 18.0,
            CaseworkType::Box => 10.0,
            CaseworkType::Drawer => 12.0,
        }
    }
}

/// How a cabinet's shelves are held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ShelfJoint {
    /// Fixed, each end in a dado across the side.
    #[default]
    Dado,
    /// Loose, on pins in System 32 rows of holes in the sides.
    Pins,
}

/// A cabinet's back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BackJoint {
    /// Between the sides, in a rabbet along each side's back edge.
    #[default]
    Rabbet,
    /// No back.
    None,
}

/// How a box's or a drawer's front and back meet its sides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CornerJoint {
    #[default]
    BoxJoint,
    DovetailThrough,
    DovetailHalfBlind,
    Rabbet,
    /// Square ends against the sides, not cut.
    Butt,
}

impl CornerJoint {
    /// The Wood Joint's kind, and whether it takes the joint depth; none
    /// for a butt joint.
    fn wood_joint(self) -> Option<(&'static str, bool)> {
        match self {
            CornerJoint::BoxJoint => Some(("box_joint", false)),
            CornerJoint::DovetailThrough => Some(("dovetail_through", false)),
            CornerJoint::DovetailHalfBlind => Some(("dovetail_half_blind", true)),
            CornerJoint::Rabbet => Some(("rabbet", true)),
            CornerJoint::Butt => None,
        }
    }
}

/// How a box's bottom is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BottomJoint {
    /// In a groove round the inside, `bottom_offset` above the box's
    /// bottom edge.
    #[default]
    Groove,
    /// In a rabbet round the bottom edge, flush with it.
    Rabbet,
}

/// A box's lid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Lid {
    #[default]
    None,
    /// A panel on top, as large as the box.
    LiftOff,
    /// The same panel, to hinge at the back.
    Hinged,
    /// A panel in grooves of the sides and the back, sliding out over the
    /// front, which is lower by the groove's place.
    Sliding,
}

/// `add_casework`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddCasework {
    #[serde(rename = "type")]
    kind: CaseworkType,
    /// Outside, along x.
    width: ValueInput,
    /// Outside, along y (front to back).
    depth: ValueInput,
    /// Outside, along z.
    height: ValueInput,
    /// The panels' (default: 18 mm a cabinet's, 10 mm a box's, 12 mm a
    /// drawer's).
    #[serde(default)]
    thickness: Option<ValueInput>,
    /// The dados', rabbets' and grooves' (default a third of the
    /// thickness).
    #[serde(default)]
    joint_depth: Option<ValueInput>,
    /// Its component's (default the type's word, made free).
    #[serde(default)]
    name: Option<String>,
    /// In a component of its own (default), or in the active component.
    #[serde(default = "yes")]
    component: bool,
    /// Every panel's material (`set_body_material`'s).
    #[serde(default)]
    material: Option<String>,
    // A cabinet's.
    #[serde(default)]
    shelves: Option<u32>,
    #[serde(default)]
    shelf_joint: Option<ShelfJoint>,
    #[serde(default)]
    back: Option<BackJoint>,
    #[serde(default)]
    back_thickness: Option<ValueInput>,
    #[serde(default)]
    doors: Option<u32>,
    #[serde(default)]
    door_gap: Option<ValueInput>,
    /// Drawers stacked in the opening (mitcad#2604, step 3), instead of
    /// shelves and doors.
    #[serde(default)]
    drawers: Option<u32>,
    // A box's and a drawer's.
    #[serde(default)]
    corner: Option<CornerJoint>,
    #[serde(default)]
    bottom: Option<BottomJoint>,
    #[serde(default)]
    bottom_thickness: Option<ValueInput>,
    #[serde(default)]
    bottom_offset: Option<ValueInput>,
    // A box's.
    #[serde(default)]
    lid: Option<Lid>,
    #[serde(default)]
    lid_thickness: Option<ValueInput>,
    #[serde(default)]
    lid_offset: Option<ValueInput>,
    // A drawer's.
    #[serde(default)]
    front_thickness: Option<ValueInput>,
    #[serde(default)]
    front_overlay: Option<ValueInput>,
    #[serde(default)]
    slide_clearance: Option<ValueInput>,
    /// A cabinet's doors' hinges (mitcad#2604, step 3): a library part as
    /// `insert_component`'s `library`, placed by its first mount frame.
    #[serde(default)]
    hinges: Option<Value>,
    /// A cabinet's drawers' or a drawer's slides, the same way.
    #[serde(default)]
    slides: Option<Value>,
}

fn yes() -> bool {
    true
}

/// A face of a panel's box, as the Box feature names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    /// Least x.
    Left,
    /// Most x.
    Right,
}

impl Side {
    fn face(self) -> &'static str {
        match self {
            Side::Left => "side3",
            Side::Right => "side1",
        }
    }
}

/// A groove or rabbet cut into `into` (panels) as a box like a panel's:
/// for a panel held on all four edges (a box's bottom, a sliding lid),
/// which is drawn at its size in the grooves, the panel grown by the
/// joints' clearance on every side.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cut {
    pub name: String,
    pub at: [String; 3],
    pub size: [String; 3],
    pub into: Vec<usize>,
}

/// A panel: a box from `at` (x, y, z) of `size` (along x, y, z), each an
/// expression of the casework's parameters.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Panel {
    pub name: String,
    pub at: [String; 3],
    pub size: [String; 3],
}

/// A Wood Joint: `panel`'s face `side` into `into`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Joint {
    pub panel: usize,
    pub side: Side,
    pub into: usize,
    pub kind: &'static str,
    /// Whether it takes the joint depth.
    pub depth: bool,
}

/// A cabinet's shelf-pin rows: a hole on each side's inside face at
/// (`y`, `z`), `depth` deep, patterned `count` times up by the pin step and
/// once more `apart` towards the back.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PinRows {
    pub left: usize,
    pub right: usize,
    /// The sides' inside faces, from x = 0.
    pub faces: [String; 2],
    pub y: String,
    pub z: String,
    pub depth: String,
    pub count: String,
    pub apart: String,
}

/// A size the parameters must give: `expression` greater than zero (or
/// not less, when not `strict`), else `message`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Check {
    pub expression: String,
    pub strict: bool,
    pub message: &'static str,
}

/// What `add_casework` makes, worked out from its fields.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Plan {
    /// The parameters: (the field, the parameter's name, its value, its
    /// comment).
    pub parameters: Vec<(&'static str, String, ValueInput, String)>,
    pub checks: Vec<Check>,
    pub panels: Vec<Panel>,
    pub joints: Vec<Joint>,
    pub cuts: Vec<Cut>,
    pub pins: Option<PinRows>,
    /// A drawer's slides: the planes of their outer faces, from x = 0.
    pub slides: Option<[String; 2]>,
    /// The doors to hinge when `hinges` is given (mitcad#2604, step 3).
    pub doors: Vec<hardware::DoorHinges>,
    /// Where the drawers' slides go when `slides` is given.
    pub slide_places: Vec<hardware::Place>,
}

/// The fields each type uses besides the sizes, `name`, `component` and
/// `material`.
fn used_fields(kind: CaseworkType) -> &'static [&'static str] {
    match kind {
        CaseworkType::Cabinet => &[
            "joint_depth",
            "shelves",
            "shelf_joint",
            "back",
            "back_thickness",
            "doors",
            "door_gap",
            "drawers",
            "slide_clearance",
            "hinges",
            "slides",
        ],
        CaseworkType::Box => &[
            "joint_depth",
            "corner",
            "bottom",
            "bottom_thickness",
            "bottom_offset",
            "lid",
            "lid_thickness",
            "lid_offset",
        ],
        CaseworkType::Drawer => &[
            "joint_depth",
            "corner",
            "bottom",
            "bottom_thickness",
            "bottom_offset",
            "front_thickness",
            "front_overlay",
            "slide_clearance",
            "slides",
        ],
    }
}

impl AddCasework {
    /// The optional fields given, by name.
    fn given(&self) -> Vec<&'static str> {
        let fields: [(&'static str, bool); 21] = [
            ("hinges", self.hinges.is_some()),
            ("slides", self.slides.is_some()),
            ("drawers", self.drawers.is_some()),
            ("joint_depth", self.joint_depth.is_some()),
            ("shelves", self.shelves.is_some()),
            ("shelf_joint", self.shelf_joint.is_some()),
            ("back", self.back.is_some()),
            ("back_thickness", self.back_thickness.is_some()),
            ("doors", self.doors.is_some()),
            ("door_gap", self.door_gap.is_some()),
            ("corner", self.corner.is_some()),
            ("bottom", self.bottom.is_some()),
            ("bottom_thickness", self.bottom_thickness.is_some()),
            ("bottom_offset", self.bottom_offset.is_some()),
            ("lid", self.lid.is_some()),
            ("lid_thickness", self.lid_thickness.is_some()),
            ("lid_offset", self.lid_offset.is_some()),
            ("front_thickness", self.front_thickness.is_some()),
            ("front_overlay", self.front_overlay.is_some()),
            ("slide_clearance", self.slide_clearance.is_some()),
            ("thickness", self.thickness.is_some()),
        ];
        fields
            .into_iter()
            .filter(|(_, given)| *given)
            .map(|(name, _)| name)
            .collect()
    }

    /// Refuses a field the type does not use, and fields that do not go
    /// together.
    fn check_fields(&self) -> Result<(), ApiError> {
        let used = used_fields(self.kind);
        if let Some(field) = self
            .given()
            .into_iter()
            .find(|f| *f != "thickness" && !used.contains(f))
        {
            return Err(ApiError(format!(
                "{} does not use the field {field}",
                self.kind.noun()
            )));
        }
        if self.shelves.is_some_and(|n| n > MAX_SHELVES) {
            return Err(ApiError(format!(
                "a cabinet has at most {MAX_SHELVES} shelves"
            )));
        }
        if self.doors.is_some_and(|n| n > 2) {
            return Err(ApiError("a cabinet has at most two doors".into()));
        }
        if self.back == Some(BackJoint::None) && self.back_thickness.is_some() {
            return Err(ApiError(
                "a cabinet without a back does not use the field back_thickness".into(),
            ));
        }
        let drawers = self.drawers.unwrap_or(0);
        if self.doors.unwrap_or(0) == 0 && drawers == 0 && self.door_gap.is_some() {
            return Err(ApiError(
                "a cabinet without doors or drawers does not use the field door_gap".into(),
            ));
        }
        if self.kind == CaseworkType::Cabinet {
            if drawers > MAX_DRAWERS {
                return Err(ApiError(format!(
                    "a cabinet has at most {MAX_DRAWERS} drawers"
                )));
            }
            if drawers > 0 && self.doors.unwrap_or(0) > 0 {
                return Err(ApiError(
                    "a cabinet has doors or drawers in front, not both".into(),
                ));
            }
            if drawers > 0 && self.shelves.unwrap_or(0) > 0 {
                return Err(ApiError(
                    "a cabinet's drawers fill it: it has no shelves".into(),
                ));
            }
            if drawers == 0 && self.slide_clearance.is_some() {
                return Err(ApiError(
                    "a cabinet without drawers does not use the field slide_clearance".into(),
                ));
            }
            if self.doors.unwrap_or(0) == 0 && self.hinges.is_some() {
                return Err(ApiError(
                    "a cabinet without doors does not use the field hinges".into(),
                ));
            }
            if drawers == 0 && self.slides.is_some() {
                return Err(ApiError(
                    "a cabinet without drawers does not use the field slides".into(),
                ));
            }
        }
        // A library part as insert_component takes it.
        for (field, part) in [("hinges", &self.hinges), ("slides", &self.slides)] {
            if let Some(part) = part
                && !(part.get("id").is_some_and(Value::is_string)
                    && part.get("component").is_some_and(Value::is_string))
            {
                return Err(ApiError(format!(
                    "the field {field} names a library's part: its library id, url and component"
                )));
            }
        }
        let lid = self.lid.unwrap_or_default();
        if lid == Lid::None && self.lid_thickness.is_some() {
            return Err(ApiError(
                "a box without a lid does not use the field lid_thickness".into(),
            ));
        }
        if lid != Lid::Sliding && self.lid_offset.is_some() {
            return Err(ApiError(
                "only a sliding lid uses the field lid_offset".into(),
            ));
        }
        if self.bottom == Some(BottomJoint::Rabbet) && self.bottom_offset.is_some() {
            return Err(ApiError(
                "a bottom in a rabbet does not use the field bottom_offset".into(),
            ));
        }
        Ok(())
    }

    /// What the command makes, its parameters named from `base`
    /// (`Cabinet1`).
    pub(crate) fn plan(&self, base: &str) -> Result<Plan, ApiError> {
        self.check_fields()?;
        let n = |key: &str| format!("{base}_{key}");
        let (w, d, h, t, j) = (
            n("Width"),
            n("Depth"),
            n("Height"),
            n("Thickness"),
            n("JointDepth"),
        );
        let word = self.kind.word();
        let mut plan = Plan {
            parameters: Vec::new(),
            checks: Vec::new(),
            panels: Vec::new(),
            joints: Vec::new(),
            cuts: Vec::new(),
            pins: None,
            slides: None,
            doors: Vec::new(),
            slide_places: Vec::new(),
        };
        let mut parameter = |field: &'static str, key: &str, value: ValueInput, what: &str| {
            plan.parameters
                .push((field, n(key), value, format!("{word} {what}")));
        };
        parameter("width", "Width", self.width.clone(), "width, outside");
        parameter("depth", "Depth", self.depth.clone(), "depth, outside");
        parameter("height", "Height", self.height.clone(), "height, outside");
        parameter(
            "thickness",
            "Thickness",
            self.thickness
                .clone()
                .unwrap_or(ValueInput::Number(self.kind.thickness())),
            "panel thickness",
        );
        parameter(
            "joint_depth",
            "JointDepth",
            self.joint_depth
                .clone()
                .unwrap_or_else(|| ValueInput::Name(format!("{t} / 3"))),
            "depth of the dados, rabbets and grooves",
        );
        let check = |plan: &mut Plan, expression: String, message: &'static str| {
            plan.checks.push(Check {
                expression,
                strict: true,
                message,
            });
        };
        check(&mut plan, w.clone(), "the width must be greater than zero");
        check(&mut plan, d.clone(), "the depth must be greater than zero");
        check(&mut plan, h.clone(), "the height must be greater than zero");
        check(
            &mut plan,
            t.clone(),
            "the panels' thickness must be greater than zero",
        );
        check(
            &mut plan,
            j.clone(),
            "the joints' depth must be greater than zero",
        );
        check(
            &mut plan,
            format!("{t} - {j}"),
            "the joints must be shallower than the panels are thick",
        );
        match self.kind {
            CaseworkType::Cabinet => self.cabinet(&mut plan, base),
            CaseworkType::Box | CaseworkType::Drawer => self.boxed(&mut plan, base),
        }
        Ok(plan)
    }

    /// A cabinet's panels and joints.
    fn cabinet(&self, plan: &mut Plan, base: &str) {
        let n = |key: &str| format!("{base}_{key}");
        let (w, d, h, t) = (n("Width"), n("Depth"), n("Height"), n("Thickness"));
        let drawers = self.drawers.unwrap_or(0);
        // Drawers fill the opening: no shelves by default with them.
        let shelves = self.shelves.unwrap_or(if drawers > 0 { 0 } else { 2 });
        let pins = self.shelf_joint.unwrap_or_default() == ShelfJoint::Pins;
        let back = self.back.unwrap_or_default() == BackJoint::Rabbet;
        let doors = self.doors.unwrap_or(0);
        let inner = format!("{w} - 2 * {t}");
        // The depth of the panels between the sides: in front of the back.
        let reach = if back {
            let b = n("BackThickness");
            plan.parameters.push((
                "back_thickness",
                b.clone(),
                self.back_thickness
                    .clone()
                    .unwrap_or(ValueInput::Number(6.0)),
                "Cabinet back thickness".into(),
            ));
            plan.checks.push(Check {
                expression: b.clone(),
                strict: true,
                message: "the back's thickness must be greater than zero",
            });
            plan.checks.push(Check {
                expression: format!("{d} - {b}"),
                strict: true,
                message: "the back must be thinner than the cabinet is deep",
            });
            format!("{d} - {b}")
        } else {
            d.clone()
        };
        plan.checks.push(Check {
            expression: format!("{w} - 2 * {t}"),
            strict: true,
            message: "the cabinet must be wider than its two sides are thick",
        });
        plan.checks.push(Check {
            expression: format!("{h} - {} * {t}", shelves + 2),
            strict: true,
            message: "the cabinet is too low for its top, bottom and shelves",
        });
        let panel = |name: &str, at: [String; 3], size: [String; 3]| Panel {
            name: name.to_owned(),
            at,
            size,
        };
        let zero = || "0".to_owned();
        plan.panels.push(panel(
            "Left Side",
            [zero(), zero(), zero()],
            [t.clone(), d.clone(), h.clone()],
        ));
        plan.panels.push(panel(
            "Right Side",
            [format!("{w} - {t}"), zero(), zero()],
            [t.clone(), d.clone(), h.clone()],
        ));
        plan.panels.push(panel(
            "Bottom",
            [t.clone(), zero(), zero()],
            [inner.clone(), reach.clone(), t.clone()],
        ));
        plan.panels.push(panel(
            "Top",
            [t.clone(), zero(), format!("{h} - {t}")],
            [inner.clone(), reach.clone(), t.clone()],
        ));
        // Both ends of the bottom and the top in rabbets at the sides'
        // ends.
        let ends = |plan: &mut Plan, panel: usize, kind: &'static str| {
            for (side, into) in [(Side::Left, 0), (Side::Right, 1)] {
                plan.joints.push(Joint {
                    panel,
                    side,
                    into,
                    kind,
                    depth: true,
                });
            }
        };
        ends(plan, 2, "rabbet");
        ends(plan, 3, "rabbet");
        // The shelves spaced evenly between the bottom and the top.
        for i in 1..=shelves {
            let mut z = format!(
                "{t} + {i} * ({h} - {} * {t}) / {}",
                shelves + 2,
                shelves + 1
            );
            if i > 1 {
                z += &format!(" + {} * {t}", i - 1);
            }
            let name = format!("Shelf {i}");
            if pins {
                let gap = PIN_SHELF_GAP;
                plan.panels.push(panel(
                    &name,
                    [format!("{t} + {gap} mm"), zero(), z],
                    [
                        format!("{inner} - {} mm", 2.0 * gap),
                        format!("{reach} - {gap} mm"),
                        t.clone(),
                    ],
                ));
            } else {
                plan.panels.push(panel(
                    &name,
                    [t.clone(), zero(), z],
                    [inner.clone(), reach.clone(), t.clone()],
                ));
                let at = plan.panels.len() - 1;
                ends(plan, at, "dado");
            }
        }
        if back {
            let b = n("BackThickness");
            plan.panels.push(panel(
                "Back",
                [t.clone(), format!("{d} - {b}"), zero()],
                [inner.clone(), b, h.clone()],
            ));
            let at = plan.panels.len() - 1;
            ends(plan, at, "rabbet");
        }
        if doors > 0 {
            let g = n("DoorGap");
            plan.parameters.push((
                "door_gap",
                g.clone(),
                self.door_gap.clone().unwrap_or(ValueInput::Number(2.0)),
                "Cabinet gap round the doors".into(),
            ));
            plan.checks.push(Check {
                expression: g.clone(),
                strict: false,
                message: "the gap round the doors must not be negative",
            });
            plan.checks.push(Check {
                expression: format!("{w} - {} * {g}", doors + 1),
                strict: true,
                message: "the doors' gaps are wider than the cabinet",
            });
            plan.checks.push(Check {
                expression: format!("{h} - 2 * {g}"),
                strict: true,
                message: "the doors' gaps are higher than the cabinet",
            });
            // Over the front, the gap round each door.
            let tall = format!("{h} - 2 * {g}");
            // Their hinges (mitcad#2604, step 3): a single door and the
            // left one hinge on the left, the right one on the right; the
            // doors high enough for the two outer hinges.
            if self.hinges.is_some() {
                plan.checks.push(Check {
                    expression: format!("{tall} - {} mm", 2.0 * hardware::HINGE_END),
                    strict: true,
                    message: "the doors are too low for their hinges",
                });
            }
            let edge = hardware::HINGE_EDGE;
            let hinged = |door: &str, x: String, x_axis: [f64; 3]| hardware::DoorHinges {
                door: door.to_owned(),
                x,
                x_axis,
                bottom: g.clone(),
                tall: tall.clone(),
            };
            if doors == 1 {
                plan.doors
                    .push(hinged("Door", format!("{g} + {edge} mm"), [-1.0, 0.0, 0.0]));
            } else {
                plan.doors.push(hinged(
                    "Left Door",
                    format!("{g} + {edge} mm"),
                    [-1.0, 0.0, 0.0],
                ));
                plan.doors.push(hinged(
                    "Right Door",
                    format!("{w} - {g} - {edge} mm"),
                    [1.0, 0.0, 0.0],
                ));
            }
            if doors == 1 {
                plan.panels.push(panel(
                    "Door",
                    [g.clone(), format!("-{t}"), g.clone()],
                    [format!("{w} - 2 * {g}"), t.clone(), tall],
                ));
            } else {
                let wide = format!("({w} - 3 * {g}) / 2");
                plan.panels.push(panel(
                    "Left Door",
                    [g.clone(), format!("-{t}"), g.clone()],
                    [wide.clone(), t.clone(), tall.clone()],
                ));
                plan.panels.push(panel(
                    "Right Door",
                    [format!("({w} + {g}) / 2"), format!("-{t}"), g],
                    [wide, t.clone(), tall],
                ));
            }
        }
        if drawers > 0 {
            self.cabinet_drawers(plan, base, drawers, &reach);
        }
        if pins {
            plan.checks.push(Check {
                expression: format!("{h} - 2 * {t} - {} mm", 2.0 * PIN_END_INSET),
                strict: false,
                message: "the cabinet is too low for rows of shelf pins",
            });
            plan.checks.push(Check {
                expression: format!("{reach} - {} mm", 2.0 * PIN_ROW_INSET + PIN_DIAMETER),
                strict: true,
                message: "the cabinet is too shallow for two rows of shelf pins",
            });
            plan.pins = Some(PinRows {
                left: 0,
                right: 1,
                faces: [t.clone(), format!("{w} - {t}")],
                y: format!("{PIN_ROW_INSET} mm"),
                z: format!("{t} + {PIN_END_INSET} mm"),
                depth: format!("2 * {t} / 3"),
                count: format!(
                    "floor(({h} - 2 * {t} - {} mm) / {PIN_STEP} mm) + 1",
                    2.0 * PIN_END_INSET
                ),
                apart: format!("{reach} - {} mm", 2.0 * PIN_ROW_INSET),
            });
        }
    }

    /// A cabinet's drawers (mitcad#2604, step 3): `drawers` drawer boxes
    /// stacked between the bottom and the top, each a Drawer's box (its
    /// sides, front, back and bottom with their joints, its own parameters
    /// `<base>_Drawer<i>_…` following the cabinet's) between the sides
    /// less the room for a slide on each side, `DRAWER_HEADROOM` lower
    /// than its share of the opening and `DRAWER_BACK_GAP` in front of the
    /// back; and a front over the cabinet's face for each, the gap round
    /// them as round doors.
    fn cabinet_drawers(&self, plan: &mut Plan, base: &str, drawers: u32, reach: &str) {
        let n = |key: &str| format!("{base}_{key}");
        let (w, h, t) = (n("Width"), n("Height"), n("Thickness"));
        let (g, sc) = (n("DoorGap"), n("SlideClearance"));
        plan.parameters.push((
            "door_gap",
            g.clone(),
            self.door_gap.clone().unwrap_or(ValueInput::Number(2.0)),
            "Cabinet gap round the drawer fronts".into(),
        ));
        plan.parameters.push((
            "slide_clearance",
            sc.clone(),
            self.slide_clearance
                .clone()
                .unwrap_or(ValueInput::Number(12.7)),
            "Cabinet room for a drawer slide on each side".into(),
        ));
        plan.checks.push(Check {
            expression: g.clone(),
            strict: false,
            message: "the gap round the drawer fronts must not be negative",
        });
        plan.checks.push(Check {
            expression: sc.clone(),
            strict: false,
            message: "the room for the slides must not be negative",
        });
        plan.checks.push(Check {
            expression: format!("{w} - 2 * {g}"),
            strict: true,
            message: "the drawer fronts' gaps are wider than the cabinet",
        });
        plan.checks.push(Check {
            expression: format!("{h} - {} * {g}", drawers + 1),
            strict: true,
            message: "the drawer fronts' gaps are higher than the cabinet",
        });
        let slot = format!("({h} - 2 * {t}) / {drawers}");
        let front_tall = format!("({h} - {} * {g}) / {drawers}", drawers + 1);
        for i in 1..=drawers {
            let sub_base = format!("{base}_Drawer{i}");
            let drawer = AddCasework {
                kind: CaseworkType::Drawer,
                width: ValueInput::Name(format!("{w} - 2 * {t} - 2 * {sc}")),
                depth: ValueInput::Name(format!("{reach} - {DRAWER_BACK_GAP} mm")),
                height: ValueInput::Name(format!("{slot} - {DRAWER_HEADROOM} mm")),
                thickness: None,
                joint_depth: None,
                name: None,
                component: false,
                material: None,
                shelves: None,
                shelf_joint: None,
                back: None,
                back_thickness: None,
                doors: None,
                door_gap: None,
                drawers: None,
                corner: None,
                bottom: None,
                bottom_thickness: None,
                bottom_offset: None,
                lid: None,
                lid_thickness: None,
                lid_offset: None,
                front_thickness: None,
                front_overlay: None,
                slide_clearance: Some(ValueInput::Name(sc.clone())),
                hinges: None,
                slides: None,
            };
            let Ok(sub) = drawer.plan(&sub_base) else {
                continue;
            };
            let sn = |key: &str| format!("{sub_base}_{key}");
            // Its box's panels where the cabinet holds it; its own front
            // (over its box) and slides are the cabinet's to make.
            let offset = plan.panels.len();
            let at = [
                format!("{t} + {sc}"),
                "0".to_owned(),
                format!("{t} + {} * {slot} + {} mm", i - 1, DRAWER_HEADROOM / 2.0),
            ];
            let shift = |own: &[String; 3]| -> [String; 3] {
                std::array::from_fn(|k| {
                    if own[k] == "0" {
                        at[k].clone()
                    } else if at[k] == "0" {
                        own[k].clone()
                    } else {
                        format!("{} + ({})", at[k], own[k])
                    }
                })
            };
            let overlay = sn("FrontOverlay");
            for (_, name, value, comment) in sub.parameters {
                if name == overlay {
                    continue;
                }
                plan.parameters
                    .push(("", name, value, format!("Cabinet drawer {i}: {comment}")));
            }
            plan.checks
                .extend(sub.checks.into_iter().filter(|c| c.expression != overlay));
            for panel in sub.panels {
                if panel.name == "Drawer Front" {
                    continue;
                }
                plan.panels.push(Panel {
                    name: format!("Drawer {i} {}", panel.name),
                    at: shift(&panel.at),
                    size: panel.size,
                });
            }
            plan.joints.extend(sub.joints.into_iter().map(|j| Joint {
                panel: j.panel + offset,
                into: j.into + offset,
                ..j
            }));
            plan.cuts.extend(sub.cuts.into_iter().map(|c| Cut {
                name: format!("Drawer {i} {}", c.name),
                at: shift(&c.at),
                size: c.size,
                into: c.into.into_iter().map(|k| k + offset).collect(),
            }));
            // The front over the cabinet's face, spaced as doors.
            plan.panels.push(Panel {
                name: format!("Drawer {i} Face"),
                at: [
                    g.clone(),
                    format!("-{}", sn("FrontThickness")),
                    format!("{g} + {} * ({front_tall} + {g})", i - 1),
                ],
                size: [
                    format!("{w} - 2 * {g}"),
                    sn("FrontThickness"),
                    front_tall.clone(),
                ],
            });
            // Its slides (mitcad#2604, step 3): on the sides' inside faces
            // at the front, halfway up its box.
            plan.slide_places.extend(hardware::slide_pair(
                &format!("Drawer {i}"),
                t.clone(),
                format!("{w} - {t}"),
                format!("{t} + {} * {slot} + {slot} / 2", i - 1),
            ));
        }
    }

    /// A box's or a drawer's panels and joints.
    fn boxed(&self, plan: &mut Plan, base: &str) {
        let n = |key: &str| format!("{base}_{key}");
        let (w, d, h, t) = (n("Width"), n("Depth"), n("Height"), n("Thickness"));
        let word = self.kind.word();
        let lid = self.lid.unwrap_or_default();
        let in_groove = self.bottom.unwrap_or_default() == BottomJoint::Groove;
        let push = |plan: &mut Plan, field: &'static str, key: &str, value: ValueInput, what| {
            plan.parameters
                .push((field, n(key), value, format!("{word} {what}")));
        };
        let positive = |plan: &mut Plan, expression: String, message: &'static str| {
            plan.checks.push(Check {
                expression,
                strict: true,
                message,
            });
        };
        let (bt, bo) = (n("BottomThickness"), n("BottomOffset"));
        push(
            plan,
            "bottom_thickness",
            "BottomThickness",
            self.bottom_thickness
                .clone()
                .unwrap_or(ValueInput::Number(6.0)),
            "bottom thickness",
        );
        positive(
            plan,
            bt.clone(),
            "the bottom's thickness must be greater than zero",
        );
        if in_groove {
            push(
                plan,
                "bottom_offset",
                "BottomOffset",
                self.bottom_offset
                    .clone()
                    .unwrap_or_else(|| ValueInput::Name(format!("{t} / 2"))),
                "bottom groove above the bottom edge",
            );
            positive(
                plan,
                format!("{bo} - {CLEARANCE} mm"),
                "the bottom's groove must be above the bottom edge",
            );
        }
        positive(
            plan,
            format!("{w} - 2 * {t}"),
            if self.kind == CaseworkType::Box {
                "the box must be wider than its two sides are thick"
            } else {
                "the drawer must be wider than its two sides are thick"
            },
        );
        positive(
            plan,
            format!("{d} - 2 * {t}"),
            if self.kind == CaseworkType::Box {
                "the box must be deeper than its front and back are thick"
            } else {
                "the drawer must be deeper than its front and back are thick"
            },
        );
        // The bottom's top, which the walls must reach past.
        let floor = if in_groove {
            format!("{bo} + {bt}")
        } else {
            bt.clone()
        };
        let (lt, lo) = (n("LidThickness"), n("LidOffset"));
        // The front's height: lower by the sliding lid and its groove.
        let front_height = if lid == Lid::Sliding {
            format!("{h} - {lo} - {lt}")
        } else {
            h.clone()
        };
        if lid != Lid::None {
            push(
                plan,
                "lid_thickness",
                "LidThickness",
                self.lid_thickness
                    .clone()
                    .unwrap_or(if lid == Lid::Sliding {
                        ValueInput::Number(6.0)
                    } else {
                        ValueInput::Name(t.clone())
                    }),
                "lid thickness",
            );
            positive(
                plan,
                lt.clone(),
                "the lid's thickness must be greater than zero",
            );
        }
        if lid == Lid::Sliding {
            push(
                plan,
                "lid_offset",
                "LidOffset",
                self.lid_offset
                    .clone()
                    .unwrap_or_else(|| ValueInput::Name(format!("{t} / 2"))),
                "lid groove below the top edge",
            );
            positive(
                plan,
                format!("{lo} - {CLEARANCE} mm"),
                "the lid's groove must be below the top edge",
            );
        }
        positive(
            plan,
            // The floor in parentheses: a bottom in a groove is a sum.
            format!("{front_height} - ({floor})"),
            if lid == Lid::Sliding {
                "the sliding lid's groove meets the bottom: make the box higher"
            } else if self.kind == CaseworkType::Box {
                "the box is too low for its bottom"
            } else {
                "the drawer is too low for its bottom"
            },
        );
        let panel = |name: &str, at: [String; 3], size: [String; 3]| Panel {
            name: name.to_owned(),
            at,
            size,
        };
        let zero = || "0".to_owned();
        let inner = format!("{w} - 2 * {t}");
        plan.panels.push(panel(
            "Left Side",
            [zero(), zero(), zero()],
            [t.clone(), d.clone(), h.clone()],
        ));
        plan.panels.push(panel(
            "Right Side",
            [format!("{w} - {t}"), zero(), zero()],
            [t.clone(), d.clone(), h.clone()],
        ));
        plan.panels.push(panel(
            "Front",
            [t.clone(), zero(), zero()],
            [inner.clone(), t.clone(), front_height],
        ));
        plan.panels.push(panel(
            "Back",
            [t.clone(), format!("{d} - {t}"), zero()],
            [inner.clone(), t.clone(), h.clone()],
        ));
        // The corners: the front's and the back's ends into the sides.
        if let Some((kind, depth)) = self.corner.unwrap_or_default().wood_joint() {
            for panel in [2, 3] {
                for (side, into) in [(Side::Left, 0), (Side::Right, 1)] {
                    plan.joints.push(Joint {
                        panel,
                        side,
                        into,
                        kind,
                        depth,
                    });
                }
            }
        }
        // The bottom, its four edges in a groove or a rabbet round the
        // inside, the joint depth into each wall: drawn at its size in
        // them, the groove or rabbet its box grown by the clearance (a
        // rabbet open below the walls).
        let c = CLEARANCE;
        let j = n("JointDepth");
        let across = format!("{w} - 2 * {t} + 2 * {j}");
        let along = format!("{d} - 2 * {t} + 2 * {j}");
        let (z, cut_z, cut_tall) = if in_groove {
            (
                bo.clone(),
                format!("{bo} - {c} mm"),
                format!("{bt} + {} mm", 2.0 * c),
            )
        } else {
            (
                zero(),
                format!("-{PAST} mm"),
                format!("{bt} + {} mm", PAST + c),
            )
        };
        plan.panels.push(panel(
            "Bottom",
            [format!("{t} - {j}"), format!("{t} - {j}"), z],
            [across.clone(), along.clone(), bt.clone()],
        ));
        plan.cuts.push(Cut {
            name: if in_groove {
                "Bottom Groove"
            } else {
                "Bottom Rabbet"
            }
            .to_owned(),
            at: [
                format!("{t} - {j} - {c} mm"),
                format!("{t} - {j} - {c} mm"),
                cut_z,
            ],
            size: [
                format!("{across} + {} mm", 2.0 * c),
                format!("{along} + {} mm", 2.0 * c),
                cut_tall,
            ],
            into: vec![0, 1, 2, 3],
        });
        match lid {
            Lid::None => {}
            Lid::LiftOff | Lid::Hinged => {
                plan.panels.push(panel(
                    "Lid",
                    [zero(), zero(), h.clone()],
                    [w.clone(), d.clone(), lt.clone()],
                ));
            }
            Lid::Sliding => {
                // Between the sides, from the front to the back's inside,
                // its sides and back edge in grooves the joint depth into
                // them, which run on out of the front.
                let z = format!("{h} - {lo} - {lt}");
                let deep = format!("{d} - {t} + {j}");
                plan.panels.push(panel(
                    "Lid",
                    [format!("{t} - {j}"), zero(), z.clone()],
                    [across.clone(), deep.clone(), lt.clone()],
                ));
                plan.cuts.push(Cut {
                    name: "Lid Groove".to_owned(),
                    at: [
                        format!("{t} - {j} - {c} mm"),
                        format!("-{PAST} mm"),
                        format!("{z} - {c} mm"),
                    ],
                    size: [
                        format!("{across} + {} mm", 2.0 * c),
                        format!("{deep} + {} mm", PAST + c),
                        format!("{lt} + {} mm", 2.0 * c),
                    ],
                    into: vec![0, 1, 3],
                });
            }
        }
        if self.kind == CaseworkType::Drawer {
            let (ft, fo, sc) = (n("FrontThickness"), n("FrontOverlay"), n("SlideClearance"));
            push(
                plan,
                "front_thickness",
                "FrontThickness",
                self.front_thickness
                    .clone()
                    .unwrap_or_else(|| ValueInput::Name(t.clone())),
                "front thickness",
            );
            push(
                plan,
                "front_overlay",
                "FrontOverlay",
                self.front_overlay
                    .clone()
                    .unwrap_or(ValueInput::Number(10.0)),
                "front past the box on each side",
            );
            push(
                plan,
                "slide_clearance",
                "SlideClearance",
                self.slide_clearance
                    .clone()
                    .unwrap_or(ValueInput::Number(12.7)),
                "room for a slide on each side",
            );
            positive(
                plan,
                ft.clone(),
                "the front's thickness must be greater than zero",
            );
            plan.checks.push(Check {
                expression: fo.clone(),
                strict: false,
                message: "the front's overlay must not be negative",
            });
            plan.checks.push(Check {
                expression: sc.clone(),
                strict: false,
                message: "the room for the slides must not be negative",
            });
            plan.panels.push(panel(
                "Drawer Front",
                [format!("-{fo}"), format!("-{ft}"), format!("-{fo}")],
                [
                    format!("{w} + 2 * {fo}"),
                    ft.clone(),
                    format!("{h} + 2 * {fo}"),
                ],
            ));
            plan.slides = Some([format!("-{sc}"), format!("{w} + {sc}")]);
            // Its slides (mitcad#2604, step 3): on those planes at the
            // front, halfway up its box.
            plan.slide_places.extend(hardware::slide_pair(
                "Drawer",
                format!("-{sc}"),
                format!("{w} + {sc}"),
                format!("{h} / 2"),
            ));
        }
    }
}

/// The uid an `add_feature` or `create_component` answered with.
fn answered(answer: &Value, key: &str) -> Result<String, ApiError> {
    answer[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| ApiError("a part of the casework was not made".into()))
}

/// A feature that failed, as the person reads it.
fn ensure_ok<K: Kernel>(doc: &Document<K>, uid: &str, what: &str) -> Result<(), ApiError> {
    let failed = || ApiError(format!("{what} could not be made"));
    let uid: FeatureUid = uid.parse().map_err(|_| failed())?;
    match doc.status(uid) {
        Some(FeatureStatus::Ok) => Ok(()),
        Some(FeatureStatus::Failed(error)) => {
            let text = if error.message.is_empty() {
                error.agent_text()
            } else {
                error.message.as_str()
            };
            Err(ApiError(format!("{what} could not be made: {text}")))
        }
        _ => Err(failed()),
    }
}

/// A component name not taken: `base`, else `base (2)`, `base (3)`, ….
fn free_component_name<K: Kernel>(doc: &Document<K>, base: &str) -> String {
    let a = doc.assembly();
    let taken = |name: &str| a.root_name == name || a.components.iter().any(|c| c.name == name);
    if !taken(base) {
        return base.to_owned();
    }
    (2..10_000)
        .map(|k| format!("{base} ({k})"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| base.to_owned())
}

/// The parameters' base not taken: `Cabinet1`, `Cabinet2`, ….
fn free_base<K: Kernel>(doc: &Document<K>, word: &str) -> String {
    let params = doc.parameters();
    (1..100_000)
        .map(|k| format!("{word}{k}"))
        .find(|base| {
            ["Width", "Depth", "Height", "Thickness", "JointDepth"]
                .iter()
                .all(|key| params.find(&format!("{base}_{key}")).is_none())
        })
        .unwrap_or_else(|| word.to_owned())
}

/// A JSON value of an expression: a plain number as one.
fn expression(text: &str) -> Value {
    match text.trim().parse::<f64>() {
        Ok(number) => json!(number),
        Err(_) => json!(text),
    }
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: CaseworkCommand,
) -> Result<Value, ApiError> {
    match command {
        CaseworkCommand::Add(c) => add(doc, &c),
        CaseworkCommand::ShopDrawings(c) => shop::add(doc, &c),
    }
}

/// `add_casework`: nothing of it stays when a step is refused
/// (mitcad#2527); one undo step `Casework Cabinet` (`Box`, `Drawer`).
fn add<K: Kernel>(doc: &mut Document<K>, c: &AddCasework) -> Result<Value, ApiError> {
    c.check_fields()?;
    doc.all_or_nothing(|doc| {
        let depth = doc.undo_depth();
        let word = c.kind.word();
        let base = free_base(doc, word);
        let plan = c.plan(&base)?;
        // Its component: a new one, or the active one (None).
        let (component, occurrence, name) = if c.component {
            let name = free_component_name(doc, c.name.as_deref().unwrap_or(word));
            let created = doc
                .run_command(json!({"cmd": "create_component", "name": name, "activate": false}))?;
            (
                Some(answered(&created, "component")?),
                created["occurrence"].clone(),
                created["name"].as_str().unwrap_or(&name).to_owned(),
            )
        } else {
            (None, Value::Null, c.name.clone().unwrap_or_default())
        };
        // Its parameters, in a group of their own.
        let mut parameters = Map::new();
        for (field, parameter, value, comment) in &plan.parameters {
            let value = serde_json::to_value(value)
                .map_err(|e| ApiError(format!("the casework's {field}: {e}")))?;
            doc.run_command(
                json!({"cmd": "add_parameter", "name": parameter, "value": value,
                                   "comment": comment, "group": base}),
            )?;
            // A cabinet's drawers' own parameters have no field of their
            // own: they follow the cabinet's.
            if !field.is_empty() {
                parameters.insert((*field).to_owned(), json!(parameter));
            }
        }
        for check in &plan.checks {
            let value = value_in(doc, &ValueInput::Name(check.expression.clone()), Unit::MM)?;
            let fine = if check.strict {
                value > 1e-9
            } else {
                value >= -1e-9
            };
            if !fine || !value.is_finite() {
                return Err(ApiError(check.message.to_owned()));
            }
        }
        let add_feature = |doc: &mut Document<K>, def: Value| -> Result<String, ApiError> {
            let mut command = json!({"cmd": "add_feature", "def": def});
            if let Some(component) = &component {
                command["component"] = json!(component);
            }
            answered(&doc.run_command(command)?, "uid")
        };
        let mut features = Vec::new();
        let mut hidden = Vec::new();
        // A box from `at` of `size`, on the XY plane or a hidden plane
        // offset from it; `rest` its operation and participants.
        let place_box = |doc: &mut Document<K>,
                         features: &mut Vec<String>,
                         hidden: &mut Vec<String>,
                         at: &[String; 3],
                         size: &[String; 3],
                         rest: Value|
         -> Result<String, ApiError> {
            let plane = if at[2] == "0" {
                json!({"type": "origin", "plane": "xy"})
            } else {
                let uid = add_feature(
                    doc,
                    json!({"type": "construction_plane", "definition": {"type": "offset",
                        "plane": "xy", "distance": expression(&at[2])}}),
                )?;
                features.push(uid.clone());
                hidden.push(uid.clone());
                json!({"type": "construction", "feature": uid})
            };
            let mut def = json!({"type": "box", "plane": plane,
                "corner": [expression(&at[0]), expression(&at[1])],
                "length": expression(&size[0]), "width": expression(&size[1]),
                "height": expression(&size[2])});
            if let (Some(def), Some(rest)) = (def.as_object_mut(), rest.as_object()) {
                def.extend(rest.clone());
            }
            let uid = add_feature(doc, def)?;
            features.push(uid.clone());
            Ok(uid)
        };
        // The panels.
        let mut panels = Vec::with_capacity(plan.panels.len());
        for panel in &plan.panels {
            let uid = place_box(
                doc,
                &mut features,
                &mut hidden,
                &panel.at,
                &panel.size,
                json!({"operation": "new_body"}),
            )?;
            ensure_ok(doc, &uid, "a panel of the casework")?;
            panels.push(uid);
        }
        // The joints.
        let mut joints = Vec::with_capacity(plan.joints.len());
        for joint in &plan.joints {
            let (panel, into) = (&panels[joint.panel], &panels[joint.into]);
            let mut def = json!({"type": "wood_joint", "kind": joint.kind,
                "body": format!("{panel}.b0"), "face": format!("{panel}:{}", joint.side.face()),
                "other": format!("{into}.b0")});
            if joint.depth {
                def["depth"] = json!(format!("{base}_JointDepth"));
            }
            let uid = add_feature(doc, def)?;
            ensure_ok(doc, &uid, "a joint of the casework")?;
            joints.push(json!({"feature": uid, "kind": joint.kind,
                "panel": plan.panels[joint.panel].name, "into": plan.panels[joint.into].name}));
            features.push(uid);
        }
        // The grooves and rabbets of the panels held on all four edges.
        let mut cuts = Vec::with_capacity(plan.cuts.len());
        for cut in &plan.cuts {
            let participants: Vec<String> = cut
                .into
                .iter()
                .map(|k| format!("{}.b0", panels[*k]))
                .collect();
            let uid = place_box(
                doc,
                &mut features,
                &mut hidden,
                &cut.at,
                &cut.size,
                json!({"operation": "cut", "participants": participants}),
            )?;
            ensure_ok(doc, &uid, "a groove of the casework")?;
            cuts.push(json!({"feature": uid, "name": cut.name}));
        }
        // The shelf pins' rows.
        let mut pin_features = Vec::new();
        if let Some(pins) = &plan.pins {
            let mut holes = Vec::new();
            for (k, (side, face)) in [(pins.left, &pins.faces[0]), (pins.right, &pins.faces[1])]
                .into_iter()
                .enumerate()
            {
                let plane = add_feature(
                    doc,
                    json!({"type": "construction_plane", "definition": {"type": "offset",
                        "plane": "yz", "distance": expression(face)}}),
                )?;
                features.push(plane.clone());
                hidden.push(plane.clone());
                // The YZ plane's frame: x along -z, y along y, its normal
                // along x; into the left side against it, into the right
                // side along it.
                let height = if k == 0 {
                    format!("-({})", pins.depth)
                } else {
                    pins.depth.clone()
                };
                let hole = add_feature(
                    doc,
                    json!({"type": "cylinder", "plane": {"type": "construction", "feature": plane},
                        "center": [format!("-({})", pins.z), pins.y.clone()],
                        "diameter": PIN_DIAMETER, "height": height, "operation": "cut",
                        "participants": [format!("{}.b0", panels[side])]}),
                )?;
                ensure_ok(doc, &hole, "a shelf-pin hole of the casework")?;
                features.push(hole.clone());
                holes.push(hole);
            }
            let pattern = add_feature(
                doc,
                json!({"type": "rectangular_pattern",
                    "objects": {"type": "features", "features": holes},
                    "direction1": {"axis": {"type": "origin", "axis": "z"},
                        "quantity": pins.count, "distance": PIN_STEP},
                    "direction2": {"axis": {"type": "origin", "axis": "y"},
                        "quantity": 2, "distance": pins.apart},
                    "distance_type": "spacing"}),
            )?;
            ensure_ok(doc, &pattern, "the shelf-pin rows of the casework")?;
            features.push(pattern.clone());
            pin_features.push(pattern);
        }
        // A drawer's slides: the planes of their outer faces.
        let mut slides = Vec::new();
        if let Some(planes) = &plan.slides {
            for distance in planes {
                let uid = add_feature(
                    doc,
                    json!({"type": "construction_plane", "definition": {"type": "offset",
                        "plane": "yz", "distance": expression(distance)}}),
                )?;
                features.push(uid.clone());
                slides.push(json!(uid));
            }
        }
        // Its hinges and slides from a library (mitcad#2604, step 3): the
        // doors' hinges as many as each door's height takes, the drawers'
        // slides in pairs.
        let mut hardware_parts = Vec::new();
        let at = occurrence.as_str().unwrap_or("").to_owned();
        let mut wanted: Vec<(&Value, &str, Vec<hardware::Place>)> = Vec::new();
        if let Some(hinges) = &c.hinges {
            let mut places = Vec::new();
            for door in &plan.doors {
                let tall = value_in(doc, &ValueInput::Name(door.tall.clone()), Unit::MM)?;
                places.extend(hardware::hinge_places(door, hardware::hinge_count(tall)));
            }
            wanted.push((hinges, "hinge", places));
        }
        if let Some(slides) = &c.slides {
            wanted.push((slides, "slide", plan.slide_places.clone()));
        }
        for (library, kind, places) in wanted {
            let placed = hardware::place(doc, component.as_deref(), &at, library, kind, &places)?;
            features.extend(placed.features);
            hidden.extend(placed.hidden);
            hardware_parts.extend(placed.parts);
        }
        for uid in &hidden {
            doc.run_command(json!({"cmd": "set_feature_visible", "uid": uid, "visible": false}))?;
        }
        // The panels' names, free in their component, and material.
        let target = match &component {
            Some(component) => component.parse().ok(),
            None => Some(doc.active_component()),
        };
        let mut taken: BTreeSet<String> = doc
            .bodies()
            .iter()
            .filter(|b| doc.body_component(b.uid) == target)
            .map(|b| b.name.clone())
            .collect();
        let mut listed = Vec::with_capacity(panels.len());
        for (panel, uid) in plan.panels.iter().zip(&panels) {
            let body = format!("{uid}.b0");
            let mut name = panel.name.clone();
            let mut k = 2;
            while taken.contains(&name) {
                name = format!("{} ({k})", panel.name);
                k += 1;
            }
            let parsed: BodyUid = body
                .parse()
                .map_err(|_| ApiError("a panel of the casework was not made".into()))?;
            if doc.body_component(parsed).is_some() {
                doc.run_command(json!({"cmd": "rename_body", "uid": body, "name": name}))?;
            }
            taken.insert(name.clone());
            if let Some(material) = &c.material {
                doc.run_command(
                    json!({"cmd": "set_body_material", "uid": body, "material": material}),
                )?;
            }
            listed.push(json!({"name": name, "feature": uid, "body": body}));
        }
        doc.merge_undo(depth, &format!("Casework {word}"));
        let component = component.unwrap_or_else(|| doc.active_component().to_string());
        Ok(json!({
            "type": word.to_lowercase(),
            "component": component,
            "occurrence": occurrence,
            "name": name,
            "group": base,
            "parameters": parameters,
            "panels": listed,
            "joints": joints,
            "grooves": cuts,
            "pins": pin_features,
            "slides": slides,
            "hardware": hardware_parts,
            "features": features,
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn command(value: Value) -> AddCasework {
        serde_json::from_value(value).unwrap()
    }

    fn names(plan: &Plan) -> Vec<&str> {
        plan.panels.iter().map(|p| p.name.as_str()).collect()
    }

    #[test]
    fn a_cabinet_has_sides_top_bottom_shelves_in_dados_and_a_back_in_rabbets() {
        let c = command(
            json!({"type": "cabinet", "width": 800, "depth": 300, "height": 1200,
                               "shelves": 3}),
        );
        let plan = c.plan("Cabinet1").unwrap();
        assert_eq!(
            names(&plan),
            [
                "Left Side",
                "Right Side",
                "Bottom",
                "Top",
                "Shelf 1",
                "Shelf 2",
                "Shelf 3",
                "Back"
            ]
        );
        // Each of the bottom, the top, the shelves and the back has both
        // ends in the sides.
        assert_eq!(plan.joints.len(), 2 * 6);
        let kinds: Vec<&str> = plan.joints.iter().map(|j| j.kind).collect();
        assert_eq!(&kinds[..4], ["rabbet"; 4]);
        assert_eq!(&kinds[4..10], ["dado"; 6]);
        assert_eq!(&kinds[10..], ["rabbet"; 2]);
        assert!(plan.joints.iter().all(|j| j.depth && j.into < 2));
        assert_eq!(plan.joints[4].panel, 4);
        assert_eq!(plan.joints[4].side, Side::Left);
        assert_eq!(plan.joints[5].side, Side::Right);
        // The second shelf, half way up between the bottom and the top.
        assert_eq!(
            plan.panels[5].at[2],
            "Cabinet1_Thickness + 2 * (Cabinet1_Height - 5 * Cabinet1_Thickness) / 4 \
             + 1 * Cabinet1_Thickness"
        );
        assert_eq!(
            plan.panels[4].size,
            [
                "Cabinet1_Width - 2 * Cabinet1_Thickness".to_owned(),
                "Cabinet1_Depth - Cabinet1_BackThickness".to_owned(),
                "Cabinet1_Thickness".to_owned()
            ]
        );
        let fields: Vec<&str> = plan.parameters.iter().map(|p| p.0).collect();
        assert_eq!(
            fields,
            [
                "width",
                "depth",
                "height",
                "thickness",
                "joint_depth",
                "back_thickness"
            ]
        );
        assert_eq!(plan.parameters[3].2, ValueInput::Number(18.0));
        assert_eq!(
            plan.parameters[4].2,
            ValueInput::Name("Cabinet1_Thickness / 3".into())
        );
        assert!(plan.pins.is_none() && plan.slides.is_none());
    }

    #[test]
    fn shelves_on_pins_have_no_joints_and_the_sides_get_rows_of_holes() {
        let c = command(
            json!({"type": "cabinet", "width": 600, "depth": 400, "height": 900,
                               "shelves": 1, "shelf_joint": "pins", "back": "none",
                               "doors": 2}),
        );
        let plan = c.plan("Cabinet2").unwrap();
        assert_eq!(
            names(&plan),
            [
                "Left Side",
                "Right Side",
                "Bottom",
                "Top",
                "Shelf 1",
                "Left Door",
                "Right Door"
            ]
        );
        // The bottom's and the top's rabbets only.
        assert_eq!(plan.joints.len(), 4);
        assert_eq!(plan.panels[4].at[0], "Cabinet2_Thickness + 1 mm");
        let pins = plan.pins.unwrap();
        assert_eq!(pins.faces[1], "Cabinet2_Width - Cabinet2_Thickness");
        assert_eq!(
            pins.count,
            "floor((Cabinet2_Height - 2 * Cabinet2_Thickness - 128 mm) / 32 mm) + 1"
        );
        assert_eq!(pins.apart, "Cabinet2_Depth - 74 mm");
        // The doors over the front, the gap round each.
        assert_eq!(
            plan.panels[6].at[0],
            "(Cabinet2_Width + Cabinet2_DoorGap) / 2"
        );
        assert_eq!(plan.panels[6].at[1], "-Cabinet2_Thickness");
    }

    #[test]
    fn a_box_has_corner_joints_a_bottom_in_a_groove_and_a_sliding_lid() {
        let c = command(
            json!({"type": "box", "width": 200, "depth": 120, "height": 80,
                               "lid": "sliding"}),
        );
        let plan = c.plan("Box1").unwrap();
        assert_eq!(
            names(&plan),
            ["Left Side", "Right Side", "Front", "Back", "Bottom", "Lid"]
        );
        // The front lower by the lid's groove.
        assert_eq!(
            plan.panels[2].size[2],
            "Box1_Height - Box1_LidOffset - Box1_LidThickness"
        );
        let joints: Vec<(usize, Side, usize, &str)> = plan
            .joints
            .iter()
            .map(|j| (j.panel, j.side, j.into, j.kind))
            .collect();
        assert_eq!(
            joints,
            [
                (2, Side::Left, 0, "box_joint"),
                (2, Side::Right, 1, "box_joint"),
                (3, Side::Left, 0, "box_joint"),
                (3, Side::Right, 1, "box_joint"),
            ]
        );
        assert!(!plan.joints[0].depth);
        // The front must reach above the bottom in its groove: the bottom's
        // top subtracted as a whole (mitcad#2604, bundle-dev-251: without the
        // parentheses its thickness was added, and a box 16 high passed).
        assert!(plan.checks.iter().any(|c| {
            c.expression
                == "Box1_Height - Box1_LidOffset - Box1_LidThickness \
                - (Box1_BottomOffset + Box1_BottomThickness)"
                && c.message
                    .starts_with("the sliding lid's groove meets the bottom")
        }));
        // The bottom and the lid drawn at their sizes in their grooves, the
        // grooves cut round the inside.
        assert_eq!(
            plan.panels[4].at,
            [
                "Box1_Thickness - Box1_JointDepth".to_owned(),
                "Box1_Thickness - Box1_JointDepth".to_owned(),
                "Box1_BottomOffset".to_owned()
            ]
        );
        assert_eq!(
            plan.panels[4].size[0],
            "Box1_Width - 2 * Box1_Thickness + 2 * Box1_JointDepth"
        );
        let cuts: Vec<(&str, &[usize])> = plan
            .cuts
            .iter()
            .map(|c| (c.name.as_str(), c.into.as_slice()))
            .collect();
        assert_eq!(
            cuts,
            [
                ("Bottom Groove", &[0, 1, 2, 3][..]),
                ("Lid Groove", &[0, 1, 3][..])
            ]
        );
        assert_eq!(
            plan.cuts[0].at,
            [
                "Box1_Thickness - Box1_JointDepth - 0.1 mm".to_owned(),
                "Box1_Thickness - Box1_JointDepth - 0.1 mm".to_owned(),
                "Box1_BottomOffset - 0.1 mm".to_owned()
            ]
        );
        assert_eq!(plan.cuts[0].size[2], "Box1_BottomThickness + 0.2 mm");
        // The lid's groove runs on out of the front.
        assert_eq!(plan.cuts[1].at[1], "-1 mm");
        assert_eq!(
            plan.cuts[1].size[1],
            "Box1_Depth - Box1_Thickness + Box1_JointDepth + 1.1 mm"
        );
    }

    #[test]
    fn a_drawer_has_a_front_over_its_box_and_room_for_its_slides() {
        let c = command(
            json!({"type": "drawer", "width": 400, "depth": 450, "height": 150,
                               "corner": "dovetail_half_blind", "bottom": "rabbet"}),
        );
        let plan = c.plan("Drawer1").unwrap();
        assert_eq!(
            names(&plan),
            [
                "Left Side",
                "Right Side",
                "Front",
                "Back",
                "Bottom",
                "Drawer Front"
            ]
        );
        assert_eq!(plan.joints.len(), 4);
        assert!(
            plan.joints
                .iter()
                .all(|j| j.kind == "dovetail_half_blind" && j.depth)
        );
        // A bottom in a rabbet: flush with the walls' bottom edges, the
        // rabbet open below them.
        assert_eq!(plan.panels[4].at[2], "0");
        assert_eq!(plan.cuts[0].name, "Bottom Rabbet");
        assert_eq!(plan.cuts[0].at[2], "-1 mm");
        assert_eq!(plan.cuts[0].size[2], "Drawer1_BottomThickness + 1.1 mm");
        assert_eq!(
            plan.slides.unwrap(),
            [
                "-Drawer1_SlideClearance".to_owned(),
                "Drawer1_Width + Drawer1_SlideClearance".to_owned()
            ]
        );
    }

    #[test]
    fn fields_the_type_does_not_use_are_refused() {
        for (value, refusal) in [
            (
                json!({"type": "box", "width": 1, "depth": 1, "height": 1, "shelves": 2}),
                "a box does not use the field shelves",
            ),
            (
                json!({"type": "cabinet", "width": 1, "depth": 1, "height": 1, "lid": "sliding"}),
                "a cabinet does not use the field lid",
            ),
            (
                json!({"type": "cabinet", "width": 1, "depth": 1, "height": 1, "doors": 3}),
                "a cabinet has at most two doors",
            ),
            (
                json!({"type": "box", "width": 1, "depth": 1, "height": 1, "lid": "hinged",
                       "lid_offset": 3}),
                "only a sliding lid uses the field lid_offset",
            ),
            (
                json!({"type": "drawer", "width": 1, "depth": 1, "height": 1, "bottom": "rabbet",
                       "bottom_offset": 3}),
                "a bottom in a rabbet does not use the field bottom_offset",
            ),
            (
                json!({"type": "cabinet", "width": 1, "depth": 1, "height": 1, "drawers": 2,
                       "doors": 1}),
                "a cabinet has doors or drawers in front, not both",
            ),
            (
                json!({"type": "cabinet", "width": 1, "depth": 1, "height": 1, "drawers": 2,
                       "shelves": 1}),
                "a cabinet's drawers fill it: it has no shelves",
            ),
            (
                json!({"type": "cabinet", "width": 1, "depth": 1, "height": 1,
                       "slide_clearance": 12}),
                "a cabinet without drawers does not use the field slide_clearance",
            ),
            (
                json!({"type": "cabinet", "width": 1, "depth": 1, "height": 1, "drawers": 21}),
                "a cabinet has at most 20 drawers",
            ),
        ] {
            let error = command(value).plan("X1").unwrap_err();
            assert_eq!(error.0, refusal);
        }
    }

    #[test]
    fn a_cabinets_drawers_are_drawer_boxes_in_its_opening_with_fronts_over_its_face() {
        let c = command(
            json!({"type": "cabinet", "width": 600, "depth": 500, "height": 720,
                               "drawers": 2}),
        );
        let plan = c.plan("Cabinet1").unwrap();
        // No shelves; the sides, bottom, top and back, then each drawer's
        // box (its sides, front, back and bottom) and its face.
        assert_eq!(
            names(&plan),
            [
                "Left Side",
                "Right Side",
                "Bottom",
                "Top",
                "Back",
                "Drawer 1 Left Side",
                "Drawer 1 Right Side",
                "Drawer 1 Front",
                "Drawer 1 Back",
                "Drawer 1 Bottom",
                "Drawer 1 Face",
                "Drawer 2 Left Side",
                "Drawer 2 Right Side",
                "Drawer 2 Front",
                "Drawer 2 Back",
                "Drawer 2 Bottom",
                "Drawer 2 Face"
            ]
        );
        // The cabinet's six rabbets, then each drawer's four box joints,
        // between its own panels.
        assert_eq!(plan.joints.len(), 6 + 2 * 4);
        assert!(plan.joints[6..10].iter().all(|j| j.kind == "box_joint"
            && (5..=8).contains(&j.panel)
            && (5..=6).contains(&j.into)));
        assert!(
            plan.joints[10..]
                .iter()
                .all(|j| (11..=14).contains(&j.panel))
        );
        // Each drawer's bottom groove in its own walls.
        assert_eq!(plan.cuts.len(), 2);
        assert_eq!(plan.cuts[1].name, "Drawer 2 Bottom Groove");
        assert_eq!(plan.cuts[1].into, vec![11, 12, 13, 14]);
        // A drawer's sizes follow the cabinet's: between its sides less the
        // slides' room, in front of the back, lower than its share.
        let value = |name: &str| {
            plan.parameters
                .iter()
                .find(|p| p.1 == name)
                .map(|p| p.2.clone())
                .unwrap_or_else(|| panic!("no {name}"))
        };
        assert_eq!(
            value("Cabinet1_Drawer1_Width"),
            ValueInput::Name(
                "Cabinet1_Width - 2 * Cabinet1_Thickness - 2 * Cabinet1_SlideClearance".into()
            )
        );
        assert_eq!(
            value("Cabinet1_Drawer2_Height"),
            ValueInput::Name("(Cabinet1_Height - 2 * Cabinet1_Thickness) / 2 - 10 mm".into())
        );
        assert_eq!(value("Cabinet1_SlideClearance"), ValueInput::Number(12.7));
        assert!(
            plan.parameters
                .iter()
                .all(|p| p.1 != "Cabinet1_Drawer1_FrontOverlay")
        );
        // The drawers' own parameters list no field of the command.
        assert!(
            plan.parameters
                .iter()
                .filter(|p| p.1.starts_with("Cabinet1_Drawer"))
                .all(|p| p.0.is_empty())
        );
        // Drawer 2's box: beside the left side and its slide, in the upper
        // half of the opening, 5 mm above its share's bottom.
        assert_eq!(
            plan.panels[11].at,
            [
                "Cabinet1_Thickness + Cabinet1_SlideClearance".to_owned(),
                "0".to_owned(),
                "Cabinet1_Thickness + 1 * (Cabinet1_Height - 2 * Cabinet1_Thickness) / 2 + 5 mm"
                    .to_owned()
            ]
        );
        // Its face over the cabinet's front, the gaps round it as doors'.
        assert_eq!(
            plan.panels[16].at,
            [
                "Cabinet1_DoorGap".to_owned(),
                "-Cabinet1_Drawer2_FrontThickness".to_owned(),
                "Cabinet1_DoorGap + 1 * ((Cabinet1_Height - 3 * Cabinet1_DoorGap) / 2 + \
                 Cabinet1_DoorGap)"
                    .to_owned()
            ]
        );
        assert_eq!(
            plan.panels[16].size[0],
            "Cabinet1_Width - 2 * Cabinet1_DoorGap"
        );
    }
}
