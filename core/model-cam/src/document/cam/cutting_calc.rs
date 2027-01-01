// SPDX-License-Identifier: MIT
//! The speeds and feeds calculator's query (`cam_cutting_calculate`,
//! docs/cam.md "Speeds and feeds calculator"): starting values for a tool
//! in a work material on a machine, from `mitcad_cam::cutting_data`.
//!
//! Two questions:
//! - **A tool's row**: the tool (as `cam_tool_put` takes it), the work
//!   material and the machine (a design machine's id, or its limits). The
//!   answer's `row` is what the tool keeps for the material: rpm, feed and
//!   plunge feed worked out for a full-width cut, so safe in every
//!   operation that uses the tool.
//! - **An operation's values**: the operation (or a new one's setup and
//!   fields); the setup's machine, the operation's tool and the setup's
//!   stock material. The answer's `changes` are the operation's own fields
//!   (`cam_operation_edit`): the speeds for its kind of cut and, where it
//!   has them, its stepover and step down.
//!
//! Nothing is changed: the app writes what the user accepts.
//!
//! What an operation's empty fields take is worked out here too
//! ([`AutoCutting`], mitcad#8008), from the design alone.

#[allow(unused_imports)]
use crate::ops::*;

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use mitcad_cam::cutting_data::{
    CalcMachine, CalcRequest, CalcResult, CalcTool, CalcToolKind, CutKind, CutterMaterial, Held,
    Limits, WorkMaterial, calculate, calculate_auto,
};
use mitcad_cam::tool::Cutting;

use super::{Document, ModelError, default_stepover, invalid};
use crate::cam::cutting_data_file::{
    CUTTING_DATA_FILE, CuttingData, read_cutting_data, used_cutting_data, write_cutting_data,
};
use crate::cam::cutting_query::{CalcMachineRef, CuttingCalculate};
use crate::cam::library::{CamLibrary, library_folder};
use crate::cam::{
    CamMachine, CamOperation, CamSetup, CamTool, CamValue, CutSize, OperationKind, StockCut,
    StockMaterial, ToolKind, ToolMaterial, ValueKind,
};
use crate::kernel::Kernel;

/// The shop's cutting data (calculator C1): the project's numbers, then
/// the user's library's (mitcad#7226); the defaults without a file. A
/// damaged file is left out, with a note saying so.
fn shop_cutting_data(project: Option<&Path>) -> (CuttingData, Vec<String>) {
    let used = used_cutting_data(project);
    let notes = used
        .problems
        .iter()
        .map(|e| {
            if used.lists_from.is_some() {
                format!("{e} Its numbers are not used.")
            } else {
                format!("{e} MitCad's own numbers are used.")
            }
        })
        .collect();
    (used.data, notes)
}

/// The calculator's tool for a MitCad tool, or why it has none.
fn calc_tool(tool: &CamTool) -> Result<CalcTool, String> {
    let kind = match &tool.shape {
        ToolKind::Flat | ToolKind::Ball | ToolKind::Bull { .. } | ToolKind::Router { .. } => {
            CalcToolKind::EndMill
        }
        ToolKind::FaceMill { .. } => CalcToolKind::FaceMill,
        ToolKind::Chamfer { .. }
        | ToolKind::Engraver { .. }
        | ToolKind::Countersink { .. }
        | ToolKind::Tapered { .. } => CalcToolKind::Chamfer,
        ToolKind::Drill { .. } => CalcToolKind::Drill,
        ToolKind::SpotDrill { .. } => CalcToolKind::SpotDrill,
        ToolKind::Tap { pitch, .. } => CalcToolKind::Tap { pitch: *pitch },
        ToolKind::Reamer => CalcToolKind::Reamer,
        other => {
            return Err(format!(
                "The calculator does not work out speeds for a {}: give them by hand.",
                other.words()
            ));
        }
    };
    let material = tool.tool_material.map(|m| match m {
        ToolMaterial::Hss => CutterMaterial::Hss,
        ToolMaterial::Cobalt => CutterMaterial::Cobalt,
        ToolMaterial::Carbide => CutterMaterial::Carbide,
        ToolMaterial::Insert => CutterMaterial::Insert,
    });
    Ok(CalcTool {
        kind,
        diameter: tool.diameter,
        flutes: tool.flutes,
        flute_length: tool.flute_length,
        material,
    })
}

/// The cut a tool's row is worked out for: one that is safe in any
/// operation (a full-width cut for a milling tool).
fn row_cut(tool: &CalcTool) -> CutKind {
    match tool.kind {
        CalcToolKind::Drill
        | CalcToolKind::SpotDrill
        | CalcToolKind::Tap { .. }
        | CalcToolKind::Reamer => CutKind::Hole,
        CalcToolKind::FaceMill => CutKind::Face,
        CalcToolKind::Chamfer => CutKind::Finish,
        CalcToolKind::EndMill => CutKind::Slot,
    }
}

/// The cut an operation makes. A Contour may meet a full width of stock
/// round the part, so it is worked out as a slot; Rest and 3D Roughing as
/// a pocket, 3D Roughing with Adaptive as adaptive clearing.
fn op_cut(kind: &OperationKind) -> Result<CutKind, String> {
    Ok(match kind {
        OperationKind::Facing { .. } => CutKind::Face,
        // A V-Carve's cone meets both walls of the stroke, as a slot does
        // (mitcad#5828); a Helical Bore's first helix cuts its full width.
        OperationKind::Contour { .. }
        | OperationKind::VCarve { .. }
        | OperationKind::Inlay {
            walls: crate::cam::InlayWallKind::Sloping,
            ..
        }
        | OperationKind::Trace { .. }
        | OperationKind::Texture { .. }
        | OperationKind::HelicalBore { .. } => CutKind::Slot,
        OperationKind::Pocket
        | OperationKind::Rest { .. }
        | OperationKind::Roughing3d {
            adaptive: false, ..
        }
        | OperationKind::Inlay {
            walls: crate::cam::InlayWallKind::Straight,
            ..
        }
        | OperationKind::VCarveClearance { .. } => CutKind::Pocket,
        OperationKind::Adaptive { .. } | OperationKind::Roughing3d { adaptive: true, .. } => {
            CutKind::Adaptive
        }
        OperationKind::Chamfer2d { .. }
        | OperationKind::RasterFinish { .. }
        | OperationKind::WaterlineFinish { .. }
        | OperationKind::HorizontalFinish
        | OperationKind::ThreadMill { .. }
        | OperationKind::Deburr { .. }
        | OperationKind::RoundFinish { .. }
        | OperationKind::SlopeFinish { .. } => CutKind::Finish,
        OperationKind::Drill { .. } => CutKind::Hole,
        other => {
            return Err(format!(
                "The calculator does not work out a {}: give its speeds by hand.",
                other.words()
            ));
        }
    })
}

/// The cut whose empty Step Down, speed and feeds the calculator works out;
/// none for the operations whose passes and feeds follow other rules (holes,
/// finishing, chamfers, V-Carves, turning).
fn auto_cut(kind: &OperationKind) -> Option<CutKind> {
    matches!(
        kind,
        OperationKind::Facing { .. }
            | OperationKind::Pocket
            | OperationKind::Contour { .. }
            | OperationKind::Trace { .. }
            | OperationKind::Texture { .. }
            | OperationKind::Rest { .. }
            | OperationKind::Adaptive { .. }
            | OperationKind::Roughing3d { .. }
            | OperationKind::VCarveClearance { .. }
            | OperationKind::Inlay {
                walls: crate::cam::InlayWallKind::Straight,
                ..
            }
    )
    .then(|| op_cut(kind).ok())
    .flatten()
}

/// Whether an operation has a stepover of its own.
fn has_stepover(kind: &OperationKind) -> bool {
    matches!(
        kind,
        OperationKind::Facing { .. }
            | OperationKind::Pocket
            | OperationKind::Adaptive { .. }
            | OperationKind::Rest { .. }
            | OperationKind::Roughing3d { .. }
            | OperationKind::VCarveClearance { .. }
            | OperationKind::Inlay {
                walls: crate::cam::InlayWallKind::Straight,
                ..
            }
    )
}

/// What an operation's empty Step Down, Spindle Speed and feeds take: the one
/// answer for its panel, its toolpath, its fingerprint and the setup sheet
/// (mitcad#8008). Worked out from the design alone (the setup's stock and
/// machine, the tool, the operation), never from the shop's cutting data file
/// of this computer, so that a saved program is the same everywhere.
pub(crate) struct AutoCutting {
    /// The spindle speed and the feeds; none for a tool without any. The
    /// operation's own values are in them where it has some.
    pub(crate) speeds: Option<Cutting>,
    /// The calculator's step down (none for a cut without levels) and what
    /// held its values; none where the tool's own values stand.
    pub(crate) calculated: Option<(Option<f64>, Limits)>,
    /// Why an operation the calculator could work out has the tool's own
    /// values: `no_material`, `no_cutting_values` (the material's) or
    /// `not_calculated` (the tool, or a value typed).
    pub(crate) uncalculated: Option<&'static str>,
}

impl AutoCutting {
    /// The calculator's step down; none: the operation's usual one.
    pub(crate) fn step_down(&self) -> Option<f64> {
        self.calculated.as_ref().and_then(|(step, _)| *step)
    }

    /// The operation's own values take more than the spindle gives, in words.
    pub(crate) fn over_power(&self) -> Option<String> {
        self.calculated
            .as_ref()
            .and_then(|(_, limits)| limits.over_power.clone())
    }
}

fn cut_word(cut: CutKind) -> Value {
    serde_json::to_value(cut).unwrap_or(Value::Null)
}

fn machine_limits(machine: &mitcad_cam::Machine) -> CalcMachine {
    CalcMachine {
        min_rpm: machine.spindle.min_rpm,
        max_rpm: machine.spindle.max_rpm,
        max_feed: machine.max_feed,
        max_feed_z: machine.max_feed_z,
        power_kw: machine.spindle.power_kw,
        rigidity: machine.rigidity,
    }
}

/// Commands and queries of this file, on a document.
pub trait CamCuttingCalcCommands<K: Kernel> {
    /// The `cam_cutting_calculate` query (module docs).
    fn cam_cutting_calculate_json(&self, query: &CuttingCalculate) -> Result<Value, ModelError>;

    /// The shop's cutting data (`cam_cutting_data`, calculator C1): the
    /// file's version and path, the mill and router material lists, the
    /// shop's numbers, every material with its label and MitCad's own
    /// numbers for each cell (what an empty cell stands for). Without a
    /// user library folder: the defaults, `folder` null (nothing to save
    /// to). A damaged file is refused in words. `library`: the user's file
    /// or the project's; `used` what the calculator uses of both, each
    /// number with the library it is from (mitcad#7226).
    fn cam_cutting_data_json(
        &self,
        library: CamLibrary,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// Saves the shop's cutting data (`cam_cutting_data_put`) as the next
    /// version of the library's file, refused when another save came
    /// in since `expected_version` was read. The design does not change.
    fn put_cam_cutting_data(
        &self,
        data: &CuttingData,
        expected_version: Option<u32>,
        library: CamLibrary,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamCuttingCalcCommands<K> for Document<K> {
    fn cam_cutting_calculate_json(&self, query: &CuttingCalculate) -> Result<Value, ModelError> {
        if query.tool.is_some() {
            return self.cam_tool_row(query);
        }
        let Some(setup_ref) = &query.setup else {
            return Err(invalid(
                "Give a tool and a machine, or an operation's setup.",
            ));
        };
        let setup = &self.state().cam.setups[self.cam_setup_index(setup_ref)?];
        let mut op: CamOperation = match query.operation {
            Some(id) => {
                let (s, o) = self.cam_operation_index(id)?;
                self.state().cam.setups[s].operations[o].clone()
            }
            None => {
                let changes = query.changes.as_deref().cloned().unwrap_or_default();
                let kind = changes
                    .kind
                    .clone()
                    .ok_or_else(|| invalid("A new operation needs its kind."))?;
                let tool = changes
                    .tool
                    .ok_or_else(|| invalid("An operation needs its tool's number."))?;
                self.new_cam_operation(setup, 0, String::new(), kind, tool)
            }
        };
        if let Some(changes) = query.changes.as_deref() {
            changes.clone().apply(&mut op);
        }
        let given = match &query.material {
            Some(StockMaterial::FromBody) | None => self.cam_stock_picked(setup),
            given => given.clone(),
        };
        let given = given.ok_or_else(|| {
            invalid("Choose the setup's Stock Material first (the setup's Stock tab).")
        })?;
        let work = self.cam_work_of(&given)?;
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state().cam.machine(m))
            .ok_or_else(|| invalid("The setup has no machine."))?;
        if machine.machine.lathe.is_some() || op.kind.is_turning() {
            return Err(invalid(
                "The calculator works for milling: give a lathe's speeds by hand.",
            ));
        }
        let tool = machine
            .tools
            .get(op.tool)
            .ok_or_else(|| invalid("The operation's tool is not in the machine's tool library."))?;
        let mut cut = op_cut(&op.kind).map_err(invalid)?;
        let mut calc_tool = calc_tool(tool).map_err(invalid)?;
        // A Contour's Width of Cut: narrower than the
        // tool, a side cut that wide; none or the whole tool, a slot. Its
        // Height of Cut: the cut's height in place of
        // the step down, which it leaves as it is.
        let mut side_width = None;
        let mut cut_height = None;
        if let OperationKind::Contour {
            width_of_cut,
            height_of_cut,
            ..
        } = &op.kind
        {
            let mm = |size: &CutSize, what: &str| -> Result<f64, ModelError> {
                let mm = match size {
                    CutSize::Percent(p) => p / 100.0 * tool.diameter,
                    CutSize::Length(v) => self
                        .cam_value(&Some(v.clone()), ValueKind::Length)
                        .map_err(invalid)?
                        .unwrap_or(tool.diameter),
                };
                if mm.is_finite() && mm > 0.0 {
                    Ok(mm)
                } else {
                    Err(invalid(format!(
                        "A Contour's {what} of Cut must be more than 0."
                    )))
                }
            };
            if let Some(width) = width_of_cut {
                let width = mm(width, "Width")?;
                if width < tool.diameter {
                    cut = CutKind::SideCut;
                    side_width = Some(width);
                }
            }
            if let Some(height) = height_of_cut {
                let height = mm(height, "Height")?;
                if tool.flute_length > 0.0 && height > tool.flute_length {
                    return Err(invalid(format!(
                        "The Height of Cut {} mm is taller than the tool's {} mm flutes.",
                        (height * 1000.0).round() / 1000.0,
                        (tool.flute_length * 1000.0).round() / 1000.0
                    )));
                }
                cut_height = Some(height);
            }
        }
        let project = self.cam_project(query.project.as_deref().map(Path::new));
        let (shop, shop_note) = shop_cutting_data(project.as_deref());
        let given = |v: &Option<CamValue>| -> Result<Option<f64>, ModelError> {
            self.cam_value(v, ValueKind::Length).map_err(invalid)
        };
        if let Some(width) = self.cam_v_bit_width(&op, tool).map_err(invalid)? {
            calc_tool.diameter = width;
        }
        let has_stepover = has_stepover(&op.kind);
        let has_levels = !matches!(
            op.kind,
            OperationKind::RasterFinish { .. }
                | OperationKind::HorizontalFinish
                | OperationKind::Chamfer2d { .. }
                | OperationKind::Drill { .. }
                | OperationKind::HelicalBore { .. }
                | OperationKind::ThreadMill { .. }
                | OperationKind::Deburr { .. }
                | OperationKind::RoundFinish { .. }
                | OperationKind::SlopeFinish { .. }
        );
        let request = CalcRequest {
            material: work.group,
            tool: calc_tool,
            machine: machine_limits(&machine.machine),
            cut,
            stepover: if has_stepover {
                given(&op.stepover)?
            } else {
                side_width
            },
            stepdown: if cut_height.is_some() {
                cut_height
            } else if has_levels {
                given(&op.depths.step_down)?
            } else {
                None
            },
            // The material's own numbers (mitcad#7215) over the shop's (the
            // cutting-data file) and the operation's own coolant
            // (calculator C1).
            shop: work.cut.numbers_over(shop.shop_numbers(work.group)),
            coolant: op.coolant,
        };
        let mut result = calculate(&request).map_err(|e| work.refused(&e))?;
        result.notes.extend(shop_note);
        let mut changes = json!({"cutting": {
            "spindle_rpm": result.spindle_rpm,
            "feed": result.feed,
            "plunge_feed": result.plunge_feed,
        }});
        if has_stepover && let Some(stepover) = result.stepover {
            changes["stepover"] = json!(stepover);
        }
        if has_levels
            && cut_height.is_none()
            && let Some(step_down) = result.stepdown
        {
            // The whole depths, so that an edit keeps the top and bottom.
            let mut depths = serde_json::to_value(&op.depths).unwrap_or_else(|_| json!({}));
            depths["step_down"] = json!(step_down);
            changes["depths"] = depths;
        }
        let mut answer = serde_json::to_value(&result).unwrap_or_else(|_| json!({}));
        work.answer(&request, &mut answer);
        answer["cut"] = cut_word(cut);
        answer["changes"] = changes;
        Ok(answer)
    }

    fn cam_cutting_data_json(
        &self,
        library: CamLibrary,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let project = self.cam_project(project);
        let project = project.as_deref();
        let folder = library_folder(library, project).ok();
        let used = used_cutting_data(project);
        let from: BTreeMap<_, BTreeMap<_, _>> = used
            .from
            .iter()
            .map(|(material, numbers)| {
                (
                    *material,
                    numbers.iter().map(|(name, l)| (name, l.id())).collect(),
                )
            })
            .collect();
        let data = match &folder {
            Some(folder) => read_cutting_data(folder).map_err(invalid)?,
            None => CuttingData::default(),
        };
        let materials: Vec<Value> = WorkMaterial::ALL
            .iter()
            .map(|m| {
                let row = m.row();
                let (carbide_f10, hss_f10) = row.drill_f10.unzip();
                json!({
                    "material": m,
                    "label": m.label(),
                    // The design material shown for it where a stock material
                    // is picked (mitcad#7215).
                    "design_material": crate::cam::material_of_word(*m),
                    "wood": m.wood(),
                    "defaults": {
                        "carbide_vc": row.carbide.vc,
                        "carbide_fz10": row.carbide.fz10,
                        "hss_vc": row.hss.vc,
                        "hss_fz10": row.hss.fz10,
                        "carbide_drill_vc": 0.7 * row.carbide.vc,
                        "carbide_drill_f10": carbide_f10,
                        "hss_drill_vc": row.hss_drill_vc,
                        "hss_drill_f10": hss_f10,
                        "tap_vc": row.tap_vc,
                    },
                })
            })
            .collect();
        Ok(json!({
            "folder": folder.as_ref().map(|f| f.display().to_string()),
            "path": folder.as_ref().map(|f| f.join(CUTTING_DATA_FILE).display().to_string()),
            "version": data.version,
            "mill_materials": data.mill_materials,
            "router_materials": data.router_materials,
            "shop": data.shop,
            "materials": materials,
            "library": library.id(),
            "used": {
                "mill_materials": used.data.mill_materials,
                "router_materials": used.data.router_materials,
                "lists_from": used.lists_from.map(CamLibrary::id),
                "shop": used.data.shop,
                "from": from,
            },
            "problems": used.problems,
        }))
    }

    fn put_cam_cutting_data(
        &self,
        data: &CuttingData,
        expected_version: Option<u32>,
        library: CamLibrary,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let project = self.cam_project(project);
        let folder = library_folder(library, project.as_deref()).map_err(|e| {
            invalid(match library {
                CamLibrary::User => {
                    "There is no user library folder to keep the cutting data in.".to_owned()
                }
                CamLibrary::Project => e,
            })
        })?;
        let (path, version) =
            write_cutting_data(&folder, data, expected_version).map_err(invalid)?;
        Ok(json!({"path": path.display().to_string(), "version": version}))
    }
}

/// The work material the calculator works in: its cutting group, how it is
/// cut, and the name it goes by.
pub(crate) struct Work {
    group: WorkMaterial,
    cut: StockCut,
    name: String,
    /// The design material's id; none for a cutting group by itself.
    id: Option<String>,
}

impl Work {
    /// The calculator's refusal with the material's own name in place of its
    /// cutting group's.
    fn refused(&self, message: &str) -> ModelError {
        invalid(message.replace(self.group.label(), &self.name))
    }

    /// What the answer says of the material: its cutting group, its name, its
    /// id, and whether a number of its own was used (`own_numbers`; else
    /// `shop` tells of the shop's).
    fn answer(&self, request: &CalcRequest, answer: &mut Value) {
        answer["material"] = json!(self.group);
        answer["material_name"] = json!(self.name);
        answer["material_id"] = json!(self.id);
        let own = self.cut.own.is_some()
            && calculate(&CalcRequest {
                shop: Some(self.cut.numbers),
                ..*request
            })
            .is_ok_and(|result| result.shop);
        if own {
            answer["own_numbers"] = json!(true);
            if let Some(fields) = answer.as_object_mut() {
                fields.remove("shop");
            }
        }
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamCuttingCalcOps<K: Kernel> {
    /// What the operation's empty Step Down, Spindle Speed and feeds take
    /// ([`AutoCutting`]).
    fn cam_auto_cutting(
        &self,
        setup: &CamSetup,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
    ) -> AutoCutting;

    /// The calculator's values for the operation's empty fields: its own
    /// values kept, the stock engaged as its toolpath engages it.
    fn cam_calculate_empty(
        &self,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        stock: &StockCut,
        cut: CutKind,
        material: WorkMaterial,
    ) -> Result<(CalcResult, Limits), String>;

    /// How wide the operation's cuts are (mm): its load, its stepover, or the
    /// one its toolpath takes for an empty field; none for a full slot.
    fn cam_cut_width(&self, op: &CamOperation, tool: &CamTool) -> Result<Option<f64>, String>;

    /// A V-Carve or a Trace with a V-bit cuts between its tip's width and its
    /// widest: the calculator takes the mean of the two as the cutter's.
    fn cam_v_bit_width(&self, op: &CamOperation, tool: &CamTool) -> Result<Option<f64>, String>;

    /// The work material given, refused in words when it is not there or has
    /// no cutting values.
    fn cam_work_of(&self, given: &StockMaterial) -> Result<Work, ModelError>;

    /// A tool's row for a work material (module docs).
    fn cam_tool_row(&self, query: &CuttingCalculate) -> Result<Value, ModelError>;
}

impl<K: Kernel> CamCuttingCalcOps<K> for Document<K> {
    fn cam_auto_cutting(
        &self,
        setup: &CamSetup,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
    ) -> AutoCutting {
        let stock = self.stock_cut(setup);
        let mut auto = AutoCutting {
            speeds: tool.speeds_in(&stock),
            calculated: None,
            uncalculated: None,
        };
        if machine.machine.lathe.is_some() {
            return auto;
        }
        let Some(cut) = auto_cut(&op.kind) else {
            return auto;
        };
        let Some(material) = stock.group else {
            auto.uncalculated = Some(match self.stock_found(setup).material() {
                Some(_) => "no_cutting_values",
                None => "no_material",
            });
            return auto;
        };
        match self.cam_calculate_empty(machine, op, tool, &stock, cut, material) {
            Ok((result, limits)) => {
                auto.speeds = Some(Cutting {
                    spindle_rpm: result.spindle_rpm,
                    feed: result.feed,
                    plunge_feed: result.plunge_feed,
                    ramp_feed: None,
                });
                auto.calculated = Some((result.stepdown, limits));
            }
            Err(_) => auto.uncalculated = Some("not_calculated"),
        }
        auto
    }

    fn cam_calculate_empty(
        &self,
        machine: &CamMachine,
        op: &CamOperation,
        tool: &CamTool,
        stock: &StockCut,
        cut: CutKind,
        material: WorkMaterial,
    ) -> Result<(CalcResult, Limits), String> {
        let own = |value: &Option<CamValue>, kind: ValueKind| -> Result<Option<f64>, String> {
            match self.cam_value(value, kind)? {
                Some(v) if !(v.is_finite() && v > 0.0) => {
                    Err("The operation's value must be more than zero.".to_owned())
                }
                v => Ok(v),
            }
        };
        let mut calc_tool = calc_tool(tool)?;
        // A tapered mill clears with its ball tip.
        calc_tool.diameter = tool.end_size().0;
        if let Some(width) = self.cam_v_bit_width(op, tool)? {
            calc_tool.diameter = width;
        }
        let request = CalcRequest {
            material,
            tool: calc_tool,
            machine: machine_limits(&machine.machine),
            cut,
            stepover: self.cam_cut_width(op, tool)?,
            stepdown: own(&op.depths.step_down, ValueKind::Length)?,
            // The design's own numbers only.
            shop: stock.numbers_over(None),
            coolant: op.coolant,
        };
        let held = Held {
            spindle_rpm: own(&op.cutting.spindle_rpm, ValueKind::Number)?,
            feed: own(&op.cutting.feed, ValueKind::Length)?,
            plunge_feed: own(&op.cutting.plunge_feed, ValueKind::Length)?,
            ceiling: tool.row_for(stock),
        };
        calculate_auto(&request, &held)
    }

    fn cam_cut_width(&self, op: &CamOperation, tool: &CamTool) -> Result<Option<f64>, String> {
        let engine_tool = tool.engine_for(&op.kind)?;
        if let Some(settings) = op.kind.adaptive_settings() {
            if let Some(load) = self.cam_value(&settings.optimal_load, ValueKind::Length)? {
                return Ok(Some(load).filter(|w| *w > 0.0));
            }
            let mut adaptive = mitcad_cam::ops::Adaptive::default();
            if let Some(degrees) = self.cam_value(&settings.max_engagement, ValueKind::Angle)? {
                adaptive.max_engagement = degrees;
            }
            let width = adaptive.radial_depth(tool.end_size().0 / 2.0);
            return Ok(Some(width).filter(|w| *w > 0.0));
        }
        if !has_stepover(&op.kind) {
            return Ok(None);
        }
        let given = self.cam_value(&op.stepover, ValueKind::Length)?;
        // A Rest Machining's loops are a Pocket's, and one after a bigger
        // tool goes round the walls whatever its stepover is.
        let width = match &op.kind {
            OperationKind::Rest { .. } => {
                let usual = default_stepover(&OperationKind::Pocket, &engine_tool);
                usual.map(|share| share.value.max(given.unwrap_or(0.0)))
            }
            kind => given.or_else(|| default_stepover(kind, &engine_tool).map(|share| share.value)),
        };
        Ok(width.filter(|w| *w > 0.0))
    }

    fn cam_v_bit_width(&self, op: &CamOperation, tool: &CamTool) -> Result<Option<f64>, String> {
        let Ok(engine_tool) = tool.engine() else {
            return Ok(None);
        };
        let mitcad_cam::tool::ToolShape::VBit {
            angle,
            tip_diameter,
        } = engine_tool.shape
        else {
            return Ok(None);
        };
        let widest = match &op.kind {
            // At the Flat Depth or where its cone ends (mitcad#5828).
            OperationKind::VCarve { flat_depth, .. } if angle > 0.0 && angle < 180.0 => {
                let tan = (angle / 2.0).to_radians().tan();
                let cone = (engine_tool.diameter - tip_diameter).max(0.0) / 2.0 / tan;
                let deepest = self
                    .cam_value(flat_depth, ValueKind::Length)?
                    .map_or(cone, |d| d.min(cone));
                Some(tip_diameter + 2.0 * deepest * tan)
            }
            // An inlay's as wide as its cone is at the surface.
            OperationKind::Inlay { half, .. } if angle > 0.0 && angle < 180.0 => {
                let tan = (angle / 2.0).to_radians().tan();
                let widest =
                    |s: mitcad_cam::ops::InlaySizes| tip_diameter + 2.0 * s.depth(*half) * tan;
                self.cam_inlay_sizes(&op.kind)
                    .ok()
                    .map(|s| widest(s).min(engine_tool.diameter))
            }
            // The line's width.
            OperationKind::Trace { .. } => self
                .cam_trace_values(op, &engine_tool)
                .ok()
                .and_then(|values| values.line_width),
            // As wide as its deepest stroke.
            OperationKind::Texture { .. } => {
                let values = self.cam_texture_values(op, Some(&engine_tool))?;
                mitcad_cam::ops::texture::half_width(&engine_tool, values.depth[1])
                    .ok()
                    .map(|half| 2.0 * half)
            }
            _ => None,
        };
        Ok(widest.map(|widest| (tip_diameter + widest) / 2.0))
    }

    fn cam_work_of(&self, given: &StockMaterial) -> Result<Work, ModelError> {
        let (cut, name) = self
            .stock_cut_of(given)
            .ok_or_else(|| invalid("The work material is not in the design."))?;
        let group = cut.group.ok_or_else(|| {
            invalid(format!(
                "{name} has no cutting values: choose what it cuts like in Material Library, or type the speeds."
            ))
        })?;
        let id = match given {
            StockMaterial::Material(id) => Some(id.clone()),
            _ => None,
        };
        Ok(Work {
            group,
            cut,
            name,
            id,
        })
    }

    fn cam_tool_row(&self, query: &CuttingCalculate) -> Result<Value, ModelError> {
        let input = query
            .tool
            .as_deref()
            .expect("a tool's question has its tool");
        let mut numbered = input.clone();
        numbered.number = numbered.number.max(1);
        let tool = numbered.resolve(self.parameters()).map_err(invalid)?;
        if tool.shape.is_turning() {
            return Err(invalid(
                "The calculator works for milling: give a lathe tool's speeds by hand.",
            ));
        }
        let given = query
            .material
            .as_ref()
            .ok_or_else(|| invalid("Choose the work material."))?;
        let work = self.cam_work_of(given)?;
        let limits = match &query.machine {
            Some(CalcMachineRef::Id(id)) => {
                let machine = self
                    .state()
                    .cam
                    .machine(id)
                    .ok_or_else(|| invalid(format!("The design has no machine {id}.")))?;
                machine_limits(&machine.machine)
            }
            Some(CalcMachineRef::Limits(l)) => CalcMachine {
                min_rpm: l.min_rpm,
                max_rpm: l.max_rpm,
                max_feed: l.max_feed,
                max_feed_z: l.max_feed_z,
                power_kw: l.power_kw,
                rigidity: l.rigidity,
            },
            None => return Err(invalid("Choose the machine the tool runs on.")),
        };
        let calc_tool = calc_tool(&tool).map_err(invalid)?;
        let cut = row_cut(&calc_tool);
        let project = self.cam_project(query.project.as_deref().map(Path::new));
        let (shop, shop_note) = shop_cutting_data(project.as_deref());
        let request = CalcRequest {
            material: work.group,
            tool: calc_tool,
            machine: limits,
            cut,
            stepover: None,
            stepdown: None,
            // A tool's row is good in every operation: flood, the material's
            // own numbers, then the shop's where they have them.
            shop: work.cut.numbers_over(shop.shop_numbers(work.group)),
            coolant: mitcad_cam::Coolant::Flood,
        };
        let mut result = calculate(&request).map_err(|e| work.refused(&e))?;
        result.notes.extend(shop_note);
        let mut answer = serde_json::to_value(&result).unwrap_or_else(|_| json!({}));
        work.answer(&request, &mut answer);
        answer["cut"] = cut_word(cut);
        // The row is the material's when it has numbers of its own, else its
        // cutting group's, which holds for every material of the group.
        answer["row"] = json!({
            "material": work.cut.own.clone().unwrap_or_else(|| work.group.word().to_owned()),
            "spindle_rpm": result.spindle_rpm,
            "feed": result.feed,
            "plunge_feed": result.plunge_feed,
        });
        // Which of the tool's lists it goes in: `design_cutting_data`.
        if work.cut.own.is_some() {
            answer["design_row"] = json!(true);
        }
        Ok(answer)
    }
}
